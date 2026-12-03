//! The template types the package gives laravel-template-engine (feature `template-engine`).
//!
//! - `mailing-list.confirm`: the confirmation email. While an active template of this type
//!   exists, it replaces the package's built-in email, in the subscriber's language.
//! - `mailing-list.campaign`: campaigns written in the template editor. Pick one with
//!   `CampaignDraft::template`; keep such templates inactive, so they only go out as campaigns.
//!
//! `laravel template-engine:install-defaults` creates an English confirmation template to start
//! from.

use laravel_template_engine::{DefaultTemplate, Recipient, TemplateData};
use serde::Serialize;

/// The data of the confirmation email.
#[derive(Serialize, TemplateData)]
#[template(
    key = "mailing-list.confirm",
    description = "Someone subscribed to a mailing list and has to confirm it",
    example = ConfirmationTemplate::example,
    defaults = ConfirmationTemplate::defaults
)]
pub struct ConfirmationTemplate {
    /// Who subscribed.
    #[template(description = "The person who subscribed")]
    pub subscriber: Recipient,
    /// The list's name.
    #[template(description = "The mailing list's name")]
    pub list: String,
    /// The confirmation link.
    #[template(description = "The link that confirms the subscription")]
    pub url: String,
    /// How many days the link works.
    #[template(description = "How many days the link works")]
    pub expires_days: u32,
}

impl ConfirmationTemplate {
    fn example() -> Self {
        Self {
            subscriber: Recipient::new("olena@example.com").name("Olena").locale("en"),
            list: "AxVi blog".into(),
            url: "https://example.com/mailing-list/confirm/1?signature=...".into(),
            expires_days: 7,
        }
    }

    fn defaults() -> Vec<DefaultTemplate> {
        vec![
            DefaultTemplate::mail("Confirmation")
                .content(
                    "en",
                    "Confirm your subscription to {{ list }}",
                    "<p>{% if subscriber.name %}Hi {{ subscriber.name }}, please{% else %}Please{% endif %} confirm \
                     your subscription to {{ list }}.</p>\n<p><a href=\"{{ url }}\">Confirm subscription</a></p>\n\
                     <p>The link works for {{ expires_days }} days. If you didn't ask for this, ignore this email.</p>",
                )
                .to(["subscriber"]),
        ]
    }
}

/// The data a campaign template sees, for each subscriber.
#[derive(Serialize, TemplateData)]
#[template(
    key = "mailing-list.campaign",
    description = "A campaign sent to every confirmed subscriber of a mailing list",
    example = CampaignTemplate::example
)]
pub struct CampaignTemplate {
    /// Who gets this copy.
    #[template(description = "The subscriber")]
    pub subscriber: Recipient,
    /// The list's name.
    #[template(description = "The mailing list's name")]
    pub list: String,
    /// The signed link that unsubscribes this subscriber.
    #[template(description = "The link that unsubscribes this person")]
    pub unsubscribe_url: String,
}

impl CampaignTemplate {
    fn example() -> Self {
        Self {
            subscriber: Recipient::new("olena@example.com").name("Olena").locale("en"),
            list: "AxVi blog".into(),
            unsubscribe_url: "https://example.com/mailing-list/unsubscribe/1?signature=...".into(),
        }
    }
}
