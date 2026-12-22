//! Campaigns: one mail to every confirmed subscriber of a `local` list.
//!
//! Sending is built to survive a crash or a deploy at any moment without anyone getting the mail
//! twice. `send` queues `PrepareCampaign`, which writes one delivery row per subscriber (a unique
//! key stops duplicates) and queues `SendDeliveries` jobs, a page of subscribers each. A job claims
//! each row with a conditional update from `pending` to `sending` before mailing it, so two
//! workers never mail the same row, and a row a crash leaves in `sending` is never mailed again by
//! itself.

use laravel::db::{self, values};
use laravel::lang;
use laravel::mail::{self, Mailable, Message};
use laravel::model::{create, update};
use laravel::queue::{Queueable, job};
use laravel::rate_limit::{self, Limit};
use laravel::stream::TryStreamExt;
use laravel::time::Timestamp;
use laravel::view::{data, view};
use serde::{Deserialize, Serialize};

use crate::config::config;
use crate::events::CampaignFinished;
use crate::lists::{self, Driver, ListConfig};
use crate::models::{Campaign, CampaignStatus, Delivery, DeliveryStatus, Format, Status, Subscriber, Suppression};
use crate::render::{Recipient, render};
use crate::routes;

/// How many subscribers one `SendDeliveries` job mails.
const PAGE: usize = 200;

/// A campaign being written: `list.campaign("Subject").markdown(body).create()`.
#[derive(Clone, Debug)]
#[must_use]
pub struct CampaignDraft {
    list: ListConfig,
    subject: String,
    format: Format,
    body: String,
    text: Option<String>,
}

impl CampaignDraft {
    pub(crate) fn new(list: ListConfig, subject: String) -> Self {
        Self {
            list,
            subject,
            format: Format::Markdown,
            body: String::new(),
            text: None,
        }
    }

    /// The body in Markdown: a `MiniJinja` template that sees `subscriber.name`,
    /// `subscriber.email`, `list.name` and `unsubscribe_url`.
    pub fn markdown(mut self, body: impl Into<String>) -> Self {
        self.format = Format::Markdown;
        self.body = body.into();
        self
    }

    /// The body in HTML, with the same variables as [`markdown`](Self::markdown).
    pub fn html(mut self, body: impl Into<String>) -> Self {
        self.format = Format::Html;
        self.body = body.into();
        self
    }

    /// Sends the laravel-template-engine template `id`, of the type `mailing-list.campaign`, in each
    /// subscriber's language. Its subject is the template's; the campaign's subject names the
    /// campaign. Keep such templates inactive, so they only go out as campaigns.
    #[cfg(feature = "template-engine")]
    pub fn template(mut self, id: i64) -> Self {
        self.format = Format::Template;
        self.body = id.to_string();
        self
    }

    /// A plain-text part of your own. Without one, the text part is generated from the HTML.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// Saves the campaign as a draft, after rendering it once for a sample subscriber, so a
    /// mistake in the template shows up now and not halfway through a send.
    ///
    /// # Errors
    ///
    /// When the list isn't `local`, the subject or body is empty, the template doesn't render, or
    /// the database fails.
    pub async fn create(self) -> laravel::Result<Campaign> {
        if self.list.driver != Driver::Local {
            return Err(laravel::Error::msg(format!(
                "the mailing list `{}` keeps its subscribers in another service, so it can't send campaigns from here",
                self.list.key
            )));
        }
        if self.subject.trim().is_empty() || self.body.trim().is_empty() {
            return Err(laravel::Error::msg("a campaign needs a subject and a body"));
        }
        if self.format == Format::Template {
            check_template(&self.body).await?;
        } else {
            render(self.format, &self.body, self.text.as_deref(), &Recipient::sample())?;
        }
        create!(Campaign {
            list: self.list.key,
            subject: self.subject,
            format: self.format,
            body: self.body,
            text: self.text,
            status: CampaignStatus::Draft,
        })
        .await
    }
}

/// How many deliveries of a campaign are in each state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Stats {
    /// Waiting for a worker.
    pub pending: u64,
    /// Claimed and not finished. After a crash these are "unknown": see
    /// [`Campaign::resend_unknown`].
    pub sending: u64,
    /// Accepted by the mailer.
    pub sent: u64,
    /// Refused by the mailer.
    pub failed: u64,
    /// Not sent because the person left or was suppressed, or the campaign was cancelled.
    pub skipped: u64,
}

impl Campaign {
    /// The mail a person called `name` at `email` would get, without sending it: for a preview
    /// page, or for a test copy to yourself with `mail::to(..).send(..)`. Its unsubscribe link
    /// leads to the home page, so a test copy can't unsubscribe anyone.
    ///
    /// # Errors
    ///
    /// When the body doesn't render, the list is gone, or the campaign is a template of
    /// laravel-template-engine, which has a preview of its own.
    pub async fn preview(&self, name: &str, email: &str) -> laravel::Result<CampaignMail> {
        if self.format == Format::Template {
            return Err(laravel::Error::msg(format!(
                "campaign {} is a template: preview it with laravel-template-engine",
                self.id
            )));
        }
        let list = lists::get(&self.list).await?.config().name.clone();
        CampaignMail::render(self, &list, Some(name), email, laravel::url::to("/"))
    }

    /// Starts sending a draft. The work happens in queued jobs.
    ///
    /// # Errors
    ///
    /// When the campaign isn't a draft any more, or the database or the queue fails.
    pub async fn send(&self) -> laravel::Result<()> {
        let started = update!(Campaign::query()
            .filter(Campaign::id.eq(self.id) & Campaign::status.eq(CampaignStatus::Draft)) {
            status: CampaignStatus::Sending,
            started_at: laravel::now(),
        })
        .await?;
        if started == 0 {
            return Err(laravel::Error::msg(format!(
                "campaign {} isn't a draft any more",
                self.id
            )));
        }
        PrepareCampaign { campaign_id: self.id }.dispatch().await?;
        Ok(())
    }

    /// Stops a campaign that is going out: deliveries no worker has claimed yet are skipped.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub async fn cancel(&self) -> laravel::Result<()> {
        let cancelled = update!(Campaign::query().filter(
            Campaign::id.eq(self.id)
                & (Campaign::status.eq(CampaignStatus::Draft) | Campaign::status.eq(CampaignStatus::Sending))
        ) {
            status: CampaignStatus::Cancelled,
            finished_at: laravel::now(),
        })
        .await?;
        if cancelled > 0 {
            update!(Delivery::query()
                .filter(Delivery::campaign_id.eq(self.id) & Delivery::status.eq(DeliveryStatus::Pending)) {
                status: DeliveryStatus::Skipped,
            })
            .await?;
        }
        Ok(())
    }

    /// How many deliveries are in each state.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub async fn stats(&self) -> laravel::Result<Stats> {
        let count = |status: DeliveryStatus| {
            Delivery::query()
                .filter(Delivery::campaign_id.eq(self.id) & Delivery::status.eq(status))
                .count()
        };
        Ok(Stats {
            pending: count(DeliveryStatus::Pending).await?,
            sending: count(DeliveryStatus::Sending).await?,
            sent: count(DeliveryStatus::Sent).await?,
            failed: count(DeliveryStatus::Failed).await?,
            skipped: count(DeliveryStatus::Skipped).await?,
        })
    }

    /// Mails the deliveries a crash left in `sending` again. Their subscribers may get the mail
    /// twice, which is why this only runs when you decide it should. Returns how many were queued.
    ///
    /// # Errors
    ///
    /// When the campaign isn't going out, or the database or the queue fails.
    pub async fn resend_unknown(&self) -> laravel::Result<u64> {
        self.requeue(DeliveryStatus::Sending).await
    }

    /// Tries the deliveries the mailer refused again. Returns how many were queued.
    ///
    /// # Errors
    ///
    /// When the campaign isn't going out, or the database or the queue fails.
    pub async fn retry_failed(&self) -> laravel::Result<u64> {
        self.requeue(DeliveryStatus::Failed).await
    }

    async fn requeue(&self, from: DeliveryStatus) -> laravel::Result<u64> {
        let fresh = Campaign::find_or_fail(self.id).await?;
        if !matches!(fresh.status, CampaignStatus::Sending | CampaignStatus::Sent) {
            return Err(laravel::Error::msg(format!("campaign {} isn't going out", self.id)));
        }
        let rows = Delivery::query()
            .filter(Delivery::campaign_id.eq(self.id) & Delivery::status.eq(from))
            .order_by(Delivery::subscriber_id.asc())
            .pluck(Delivery::subscriber_id)
            .await?;
        if rows.is_empty() {
            return Ok(0);
        }
        update!(Delivery::query().filter(Delivery::campaign_id.eq(self.id) & Delivery::status.eq(from)) {
            status: DeliveryStatus::Pending,
        })
        .await?;
        update!(Campaign::query().filter(Campaign::id.eq(self.id)) {
            status: CampaignStatus::Sending,
            finished_at: None::<Timestamp>,
        })
        .await?;
        for page in rows.chunks(PAGE) {
            SendDeliveries {
                campaign_id: self.id,
                subscriber_ids: page.to_vec(),
            }
            .dispatch()
            .await?;
        }
        Ok(rows.len() as u64)
    }
}

/// Writes a delivery row for every confirmed subscriber and queues the jobs that mail them.
/// Running it again changes nothing that is already written.
#[derive(Debug, Queueable)]
pub struct PrepareCampaign {
    /// The campaign.
    pub campaign_id: i64,
}

#[job(name = "mailing-list.prepare-campaign", tries = 3, backoff = [10.seconds(), 1.minutes()])]
impl PrepareCampaign {
    async fn handle(self) -> laravel::Result<()> {
        let Some(mut campaign) = Campaign::find(self.campaign_id).await? else {
            return Ok(());
        };
        if campaign.status != CampaignStatus::Sending {
            return Ok(());
        }
        if campaign.prepared_at.is_none() {
            let mut pages = Subscriber::query()
                .filter(Subscriber::list.eq(&campaign.list) & Subscriber::status.eq(Status::Subscribed))
                .chunk_by_id(PAGE as u64);
            while let Some(page) = pages.try_next().await? {
                let ids: Vec<i64> = page.iter().map(|subscriber| subscriber.id).collect();
                let now = laravel::now().timestamp();
                let rows: Vec<_> = ids
                    .iter()
                    .map(|id| {
                        values! {
                            campaign_id: campaign.id,
                            subscriber_id: *id,
                            status: "pending",
                            attempts: 0,
                            created_at: now,
                            updated_at: now,
                        }
                    })
                    .collect();
                db::table("mailing_list_deliveries").insert_or_ignore(rows).await?;
                SendDeliveries {
                    campaign_id: campaign.id,
                    subscriber_ids: ids,
                }
                .dispatch()
                .await?;
            }
            update!(campaign {
                prepared_at: laravel::now(),
            })
            .await?;
        }
        finish_if_done(campaign.id).await
    }
}

/// Mails one page of a campaign's subscribers.
#[derive(Debug, Queueable)]
pub struct SendDeliveries {
    /// The campaign.
    pub campaign_id: i64,
    /// The subscribers this job mails.
    pub subscriber_ids: Vec<i64>,
}

#[job(name = "mailing-list.send-deliveries", retry_for = 6.hours(), max_errors = 3)]
impl SendDeliveries {
    async fn handle(self) -> laravel::Result<()> {
        let Some(campaign) = Campaign::find(self.campaign_id).await? else {
            return Ok(());
        };
        if campaign.status != CampaignStatus::Sending {
            return Ok(());
        }
        let list_name = match lists::get(&campaign.list).await {
            Ok(list) => list.config().name.clone(),
            Err(_) => campaign.list.clone(),
        };
        let per_second = config().per_second;
        for subscriber_id in &self.subscriber_ids {
            if per_second > 0 {
                // Over the limit, `??` puts the job back on the queue; rows it already claimed
                // are done, and the rest are still `pending` for the next run.
                rate_limit::attempt("mailing-list:send", Limit::per_second(per_second)).await??;
            }
            deliver(&campaign, &list_name, *subscriber_id).await?;
        }
        finish_if_done(campaign.id).await
    }
}

/// Claims one delivery and mails it.
async fn deliver(campaign: &Campaign, list_name: &str, subscriber_id: i64) -> laravel::Result<()> {
    let row = Delivery::query().filter(
        Delivery::campaign_id.eq(campaign.id)
            & Delivery::subscriber_id.eq(subscriber_id)
            & Delivery::status.eq(DeliveryStatus::Pending),
    );
    let claimed = update!(row {
        status: DeliveryStatus::Sending,
        attempts += 1,
    })
    .await?;
    if claimed == 0 {
        return Ok(());
    }
    let mark = |status: DeliveryStatus| {
        Delivery::query()
            .filter(Delivery::campaign_id.eq(campaign.id) & Delivery::subscriber_id.eq(subscriber_id))
            .update()
            .status(status)
    };

    let subscriber = Subscriber::find(subscriber_id).await?;
    let Some(subscriber) = subscriber.filter(|s| s.status == Status::Subscribed) else {
        mark(DeliveryStatus::Skipped).await?;
        return Ok(());
    };
    if Suppression::first_where(Suppression::email.eq(&subscriber.email))
        .await?
        .is_some()
    {
        mark(DeliveryStatus::Skipped).await?;
        return Ok(());
    }

    let sent = if campaign.format == Format::Template {
        send_template(campaign, list_name, &subscriber).await
    } else {
        match CampaignMail::new(campaign, list_name, &subscriber) {
            Ok(mail) => {
                let mut message = mail::to(subscriber.email.as_str());
                if let Some(locale) = &subscriber.locale {
                    message = message.locale(locale);
                }
                message.send(mail).await.map(|_| ())
            }
            Err(error) => Err(error),
        }
    };
    match sent {
        Ok(()) => mark(DeliveryStatus::Sent).sent_at(laravel::now()).await?,
        Err(error) => mark(DeliveryStatus::Failed).error(error.to_string()).await?,
    };
    Ok(())
}

/// Hands one subscriber's copy of a template campaign to laravel-template-engine, with the
/// one-click unsubscribe headers. The template engine's queue sends it.
#[cfg(feature = "template-engine")]
async fn send_template(campaign: &Campaign, list_name: &str, subscriber: &Subscriber) -> laravel::Result<()> {
    let id: i64 = campaign
        .body
        .parse()
        .map_err(|_| laravel::Error::msg("the campaign doesn't name a template"))?;
    let unsubscribe_url = laravel::url::signed_route(routes::unsubscribe, subscriber.id)?;
    let mut recipient = laravel_template_engine::Recipient::new(&subscriber.email);
    if let Some(name) = &subscriber.name {
        recipient = recipient.name(name);
    }
    if let Some(locale) = &subscriber.locale {
        recipient = recipient.locale(locale);
    }
    let queued = laravel_template_engine::mail(crate::templates::CampaignTemplate {
        subscriber: recipient,
        list: list_name.to_owned(),
        unsubscribe_url: unsubscribe_url.clone(),
    })
    .template(id)
    .header("List-Unsubscribe", format!("<{unsubscribe_url}>"))
    .header("List-Unsubscribe-Post", "List-Unsubscribe=One-Click")
    .send()
    .await?;
    if queued == 0 {
        return Err(laravel::Error::msg(format!(
            "template {id} is gone, or doesn't send to `subscriber`"
        )));
    }
    Ok(())
}

#[cfg(not(feature = "template-engine"))]
#[allow(clippy::unused_async)]
async fn send_template(_: &Campaign, _: &str, _: &Subscriber) -> laravel::Result<()> {
    Err(laravel::Error::msg(
        "this campaign uses a template: enable the `template-engine` feature of laravel-mailing-list",
    ))
}

/// Checks that `id` names an email template of the type `mailing-list.campaign`.
#[cfg(feature = "template-engine")]
async fn check_template(id: &str) -> laravel::Result<()> {
    use laravel_template_engine::{Kind, Template};

    let id: i64 = id
        .parse()
        .map_err(|_| laravel::Error::msg("the campaign doesn't name a template"))?;
    let template = Template::find(id)
        .await?
        .ok_or_else(|| laravel::Error::msg(format!("there is no template {id}")))?;
    if template.type_key != "mailing-list.campaign" || template.kind != Kind::Mail {
        return Err(laravel::Error::msg(format!(
            "template {id} isn't an email template of the type `mailing-list.campaign`"
        )));
    }
    Ok(())
}

#[cfg(not(feature = "template-engine"))]
#[allow(clippy::unused_async)]
async fn check_template(_: &str) -> laravel::Result<()> {
    Ok(())
}

/// Marks the campaign sent once it is prepared and no delivery is waiting or in flight, and
/// dispatches [`CampaignFinished`] exactly once.
async fn finish_if_done(campaign_id: i64) -> laravel::Result<()> {
    let Some(campaign) = Campaign::find(campaign_id).await? else {
        return Ok(());
    };
    if campaign.status != CampaignStatus::Sending || campaign.prepared_at.is_none() {
        return Ok(());
    }
    let open = Delivery::query()
        .filter(
            Delivery::campaign_id.eq(campaign_id)
                & (Delivery::status.eq(DeliveryStatus::Pending) | Delivery::status.eq(DeliveryStatus::Sending)),
        )
        .count()
        .await?;
    if open > 0 {
        return Ok(());
    }
    let finished = update!(Campaign::query()
        .filter(Campaign::id.eq(campaign_id) & Campaign::status.eq(CampaignStatus::Sending)) {
        status: CampaignStatus::Sent,
        finished_at: laravel::now(),
    })
    .await?;
    if finished == 1 {
        let stats = campaign.stats().await?;
        CampaignFinished {
            campaign_id,
            list: campaign.list.clone(),
            sent: stats.sent,
            failed: stats.failed,
            skipped: stats.skipped,
        }
        .dispatch()
        .await?;
    }
    Ok(())
}

/// One subscriber's copy of a campaign. Its frame is the view `mailing-list::mail.campaign`;
/// override it in `resources/views/vendor/mailing-list/mail/campaign.html`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CampaignMail {
    /// The campaign.
    pub campaign_id: i64,
    /// The subject.
    pub subject: String,
    /// The list's name.
    pub list: String,
    /// The body, rendered for this subscriber.
    pub html: String,
    /// The plain-text part, if the campaign has one.
    pub text: Option<String>,
    /// The signed link that unsubscribes this subscriber.
    pub unsubscribe_url: String,
}

impl CampaignMail {
    fn new(campaign: &Campaign, list: &str, subscriber: &Subscriber) -> laravel::Result<Self> {
        let unsubscribe_url = laravel::url::signed_route(routes::unsubscribe, subscriber.id)?;
        Self::render(
            campaign,
            list,
            subscriber.name.as_deref(),
            &subscriber.email,
            unsubscribe_url,
        )
    }

    fn render(
        campaign: &Campaign,
        list: &str,
        name: Option<&str>,
        email: &str,
        unsubscribe_url: String,
    ) -> laravel::Result<Self> {
        let rendered = render(
            campaign.format,
            &campaign.body,
            campaign.text.as_deref(),
            &Recipient {
                name,
                email,
                list,
                unsubscribe_url: &unsubscribe_url,
            },
        )?;
        Ok(Self {
            campaign_id: campaign.id,
            subject: campaign.subject.clone(),
            list: list.to_owned(),
            html: rendered.html,
            text: rendered.text,
            unsubscribe_url,
        })
    }
}

impl Mailable for CampaignMail {
    fn build(&self) -> laravel::Result<Message> {
        let mut message = Message::new()
            .subject(&self.subject)
            .view(view(
                "mailing-list::mail.campaign",
                data! { content => self.html, list => self.list, unsubscribe_url => self.unsubscribe_url },
            ))
            .header("List-Unsubscribe", format!("<{}>", self.unsubscribe_url))
            .header("List-Unsubscribe-Post", "List-Unsubscribe=One-Click");
        if let Some(text) = &self.text {
            message = message.text(format!(
                "{text}\n\n--\n{} {}\n",
                lang::get!("Unsubscribe from :list:", list = self.list),
                self.unsubscribe_url
            ));
        }
        Ok(message)
    }
}
