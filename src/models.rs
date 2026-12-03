//! The package's tables, as Laravel Rust models. Only lists with the `local` driver write them.

use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// Where a subscription stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Asked to subscribe, hasn't confirmed yet. Gets no campaigns.
    Pending,
    /// Confirmed. Gets campaigns.
    Subscribed,
    /// Left the list. Gets nothing until they subscribe and confirm again.
    Unsubscribed,
}

/// One person on one list. The same address on two lists is two rows, as in Mailchimp.
#[model(table = "mailing_list_subscribers")]
pub struct Subscriber {
    /// The key.
    pub id: i64,
    /// The list's key, as given to `MailingListServiceProvider::list`.
    pub list: String,
    /// The address, lowercased.
    pub email: String,
    /// The name, if the form asked for one.
    pub name: Option<String>,
    /// The language the person reads, such as `en`.
    pub locale: Option<String>,
    /// Where the subscription stands.
    pub status: Status,
    /// Where they subscribed, such as `footer-form`: part of the consent record.
    pub consent_source: Option<String>,
    /// The IP address they subscribed from: part of the consent record.
    pub consent_ip: Option<String>,
    /// When they last asked to subscribe.
    pub requested_at: Timestamp,
    /// When the last confirmation email was queued.
    pub confirmation_sent_at: Option<Timestamp>,
    /// When they confirmed.
    pub confirmed_at: Option<Timestamp>,
    /// When they left.
    pub unsubscribed_at: Option<Timestamp>,
    /// When the row was created.
    pub created_at: Option<Timestamp>,
    /// When the row last changed.
    pub updated_at: Option<Timestamp>,
}

/// Why an address is suppressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SuppressionReason {
    /// Someone added it by hand.
    Manual,
    /// Mail to it bounced for good.
    Bounce,
    /// Its owner marked a mail as spam.
    Complaint,
}

/// An address that never gets mail from any list again: checked when someone subscribes and right
/// before each send.
#[model(table = "mailing_list_suppressions")]
pub struct Suppression {
    /// The key.
    pub id: i64,
    /// The address, lowercased.
    pub email: String,
    /// Why.
    pub reason: SuppressionReason,
    /// A note for people.
    pub note: Option<String>,
    /// When it was added.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
}

/// What a campaign's body is written in. Both are `MiniJinja` templates rendered for each
/// subscriber; Markdown is turned into HTML afterwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// Markdown.
    Markdown,
    /// HTML.
    Html,
    /// A `mailing-list.campaign` template of laravel-template-engine; `body` holds its id.
    Template,
}

/// Where a campaign stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CampaignStatus {
    /// Written, not sent. Can still change.
    Draft,
    /// Going out.
    Sending,
    /// Every delivery is done.
    Sent,
    /// Stopped: deliveries not yet claimed are skipped.
    Cancelled,
}

/// One mail to every confirmed subscriber of a `local` list.
#[model(table = "mailing_list_campaigns")]
pub struct Campaign {
    /// The key.
    pub id: i64,
    /// The list's key.
    pub list: String,
    /// The subject.
    pub subject: String,
    /// What `body` is written in.
    pub format: Format,
    /// The body: a `MiniJinja` template that sees `subscriber`, `list` and `unsubscribe_url`.
    pub body: String,
    /// A plain-text part. Without it, the text part is generated from the HTML.
    pub text: Option<String>,
    /// Where it stands.
    pub status: CampaignStatus,
    /// When sending started.
    pub started_at: Option<Timestamp>,
    /// When every delivery row was created.
    pub prepared_at: Option<Timestamp>,
    /// When the last delivery was done.
    pub finished_at: Option<Timestamp>,
    /// When the row was created.
    pub created_at: Option<Timestamp>,
    /// When the row last changed.
    pub updated_at: Option<Timestamp>,
}

/// Where one subscriber's copy of a campaign stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryStatus {
    /// Waiting for a worker.
    Pending,
    /// A worker claimed it. A row left here by a crash is "unknown": the mail may or may not have
    /// left, so it is never resent automatically.
    Sending,
    /// The mailer accepted it.
    Sent,
    /// The mailer refused it; `error` says why.
    Failed,
    /// Not sent: the subscriber left, was suppressed, or the campaign was cancelled.
    Skipped,
}

/// One subscriber's copy of a campaign. The unique key on (campaign, subscriber) is what makes
/// a campaign go to each subscriber at most once.
#[model(table = "mailing_list_deliveries")]
pub struct Delivery {
    /// The key.
    pub id: i64,
    /// The campaign.
    pub campaign_id: i64,
    /// The subscriber.
    pub subscriber_id: i64,
    /// Where it stands.
    pub status: DeliveryStatus,
    /// How many times a worker claimed it.
    #[default]
    pub attempts: i32,
    /// Why the mailer refused it.
    pub error: Option<String>,
    /// When the mailer accepted it.
    pub sent_at: Option<Timestamp>,
    /// When the row was created.
    pub created_at: Option<Timestamp>,
    /// When the row last changed.
    pub updated_at: Option<Timestamp>,
}
