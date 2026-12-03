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
