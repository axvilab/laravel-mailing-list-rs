//! The `local` driver: subscribers in the application's database.

use laravel::lang;
use laravel::mail::{self, Mailable, Message};
use laravel::model::{FoundOrCreated, create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::view::{data, view};

use crate::config::config;
use crate::email::Email;
use crate::events::{Confirmed, Forgotten, SubscriptionRequested, Unsubscribed};
use crate::lists::{ListConfig, Subscribed, Subscription};
use crate::models::{Status, Subscriber, Suppression};
use crate::routes;

pub(crate) async fn subscribe(
    list: &ListConfig,
    email: &Email,
    subscription: Subscription,
) -> laravel::Result<Subscribed> {
    if is_suppressed(email).await? {
        return Ok(Subscribed::Pending);
    }
    let found = Subscriber::first_or_create(
        Subscriber::list.eq(&list.key) & Subscriber::email.eq(email.as_str()),
        create!(Subscriber {
            name: subscription.name.clone(),
            locale: subscription.locale.clone(),
            status: Status::Pending,
            consent_source: subscription.source.clone(),
            consent_ip: subscription.ip.clone(),
            requested_at: laravel::now(),
            ..
        }),
    )
    .found_or_created()
    .await?;

    let subscriber = match found {
        FoundOrCreated::Created(subscriber) => subscriber,
        FoundOrCreated::Found(subscriber) => match subscriber.status {
            Status::Subscribed => return Ok(Subscribed::AlreadySubscribed),
            Status::Pending if sent_recently(&subscriber) => return Ok(Subscribed::Pending),
            Status::Pending | Status::Unsubscribed => {
                let mut subscriber = subscriber;
                update!(subscriber {
                    name: subscription.name.or(subscriber.name.clone()),
                    locale: subscription.locale.or(subscriber.locale.clone()),
                    status: Status::Pending,
                    consent_source: subscription.source,
                    consent_ip: subscription.ip,
                    requested_at: laravel::now(),
                    confirmed_at: None::<Timestamp>,
                    unsubscribed_at: None::<Timestamp>,
                })
                .await?;
                subscriber
            }
        },
    };

    send_confirmation(list, subscriber).await?;
    SubscriptionRequested {
        list: list.key.clone(),
        email: email.to_string(),
    }
    .dispatch()
    .await?;
    Ok(Subscribed::Pending)
}

fn sent_recently(subscriber: &Subscriber) -> bool {
    let wait = i64::from(config().confirm_resend_minutes).minutes();
    subscriber
        .confirmation_sent_at
        .is_some_and(|sent| sent.plus(wait).is_future())
}

async fn send_confirmation(list: &ListConfig, mut subscriber: Subscriber) -> laravel::Result<()> {
    let settings = config();
    let expires = i64::from(settings.confirm_expires_days).days();
    let url = laravel::url::temporary_signed_route(routes::confirm, expires, subscriber.id)?;
    if from_template_engine(list, &subscriber, &url, settings.confirm_expires_days).await? {
        update!(subscriber {
            confirmation_sent_at: laravel::now(),
        })
        .await?;
        return Ok(());
    }
    let mailable = ConfirmSubscription {
        subject: confirm_subject(&settings.confirm_subject, subscriber.locale.as_deref()).replace("{list}", &list.name),
        list: list.name.clone(),
        name: subscriber.name.clone(),
        url,
        expires_days: settings.confirm_expires_days,
    };
    let mut message = mail::to(subscriber.email.as_str());
    if let Some(locale) = &subscriber.locale {
        message = message.locale(locale);
    }
    message.queue(mailable).await?;
    update!(subscriber {
        confirmation_sent_at: laravel::now(),
    })
    .await?;
    Ok(())
}

/// The subject in the subscriber's language, or in the current one when theirs isn't known.
fn confirm_subject(subject: &str, locale: Option<&str>) -> String {
    let Some(locale) = locale else {
        return lang::get!(subject);
    };

    let current = lang::locale();
    lang::set_locale(locale);
    let translated = lang::get!(subject);
    lang::set_locale(current);

    translated
}

/// Sends the confirmation through laravel-template-engine when an active `mailing-list.confirm`
/// template exists. Returns whether it did.
#[cfg(feature = "template-engine")]
async fn from_template_engine(
    list: &ListConfig,
    subscriber: &Subscriber,
    url: &str,
    expires_days: u32,
) -> laravel::Result<bool> {
    let enabled = laravel::resolve::<crate::UseTemplateEngine>()
        .await
        .is_ok_and(|use_it| use_it.0);
    if !enabled {
        return Ok(false);
    }
    let mut recipient = laravel_template_engine::Recipient::new(&subscriber.email);
    if let Some(name) = &subscriber.name {
        recipient = recipient.name(name);
    }
    if let Some(locale) = &subscriber.locale {
        recipient = recipient.locale(locale);
    }
    let queued = laravel_template_engine::send(crate::templates::ConfirmationTemplate {
        subscriber: recipient,
        list: list.name.clone(),
        url: url.to_owned(),
        expires_days,
    })
    .await?;
    Ok(queued > 0)
}

#[cfg(not(feature = "template-engine"))]
#[allow(clippy::unused_async)]
async fn from_template_engine(_: &ListConfig, _: &Subscriber, _: &str, _: u32) -> laravel::Result<bool> {
    Ok(false)
}

/// The email with the link that confirms a subscription. Its view is
/// `mailing-list::mail.confirm`; override it in
/// `resources/views/vendor/mailing-list/mail/confirm.html`.
#[derive(Clone, Debug)]
pub struct ConfirmSubscription {
    /// The subject.
    pub subject: String,
    /// The list's name.
    pub list: String,
    /// The person's name, if known.
    pub name: Option<String>,
    /// The confirmation link.
    pub url: String,
    /// How many days the link works.
    pub expires_days: u32,
}

impl Mailable for ConfirmSubscription {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new().subject(&self.subject).view(view(
            "mailing-list::mail.confirm",
            data! {
                list => self.list,
                name => self.name,
                url => self.url,
                expires_days => self.expires_days,
            },
        )))
    }
}

/// Confirms the subscription `subscriber`. Confirming twice is fine.
pub(crate) async fn confirm(mut subscriber: Subscriber) -> laravel::Result<Subscriber> {
    if subscriber.status == Status::Subscribed {
        return Ok(subscriber);
    }
    update!(subscriber {
        status: Status::Subscribed,
        confirmed_at: laravel::now(),
        unsubscribed_at: None::<Timestamp>,
    })
    .await?;
    Confirmed {
        list: subscriber.list.clone(),
        email: subscriber.email.clone(),
    }
    .dispatch()
    .await?;
    Ok(subscriber)
}

pub(crate) async fn unsubscribe(list: &ListConfig, email: &Email) -> laravel::Result<()> {
    if let Some(subscriber) = find(list, email).await? {
        leave(subscriber).await?;
    }
    Ok(())
}

/// Takes `subscriber` off their list. Doing it twice is fine.
pub(crate) async fn leave(mut subscriber: Subscriber) -> laravel::Result<Subscriber> {
    if subscriber.status == Status::Unsubscribed {
        return Ok(subscriber);
    }
    update!(subscriber {
        status: Status::Unsubscribed,
        unsubscribed_at: laravel::now(),
    })
    .await?;
    Unsubscribed {
        list: subscriber.list.clone(),
        email: subscriber.email.clone(),
    }
    .dispatch()
    .await?;
    Ok(subscriber)
}

pub(crate) async fn status(list: &ListConfig, email: &Email) -> laravel::Result<Option<Status>> {
    Ok(find(list, email).await?.map(|subscriber| subscriber.status))
}

pub(crate) async fn forget(list: &ListConfig, email: &Email) -> laravel::Result<()> {
    let Some(subscriber) = find(list, email).await? else {
        return Ok(());
    };
    subscriber.delete().await?;
    Forgotten {
        list: list.key.clone(),
        email: email.to_string(),
    }
    .dispatch()
    .await
}

async fn find(list: &ListConfig, email: &Email) -> laravel::Result<Option<Subscriber>> {
    Subscriber::first_where(Subscriber::list.eq(&list.key) & Subscriber::email.eq(email.as_str())).await
}

async fn is_suppressed(email: &Email) -> laravel::Result<bool> {
    Ok(Suppression::first_where(Suppression::email.eq(email.as_str()))
        .await?
        .is_some())
}
