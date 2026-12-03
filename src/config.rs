//! The package's settings.

use laravel::config::Section;

/// The package's settings, read from the environment. Every one has a default, so nothing needs
/// to be set. An application changes them in `with_config`:
///
/// ```no_run
/// # use laravel::Application;
/// use laravel_mailing_list::MailingListConfig;
///
/// # let _ =
/// Application::configure().with_config(|config, _| {
///     config.section_mut::<MailingListConfig>().prefix = "newsletter".into();
/// })
/// # ;
/// ```
#[derive(Debug, Clone, Section)]
pub struct MailingListConfig {
    /// The path the package's pages live under: `/{prefix}/confirm/..` and so on.
    #[env("MAILING_LIST_PREFIX", default = "mailing-list".to_owned())]
    pub prefix: String,
    /// Whether the package registers `POST /{prefix}/{list}/subscribe` for subscribe forms.
    #[env("MAILING_LIST_SUBSCRIBE_ROUTE", default = true)]
    pub subscribe_route: bool,
    /// How many subscribe requests one IP address may send a minute.
    #[env("MAILING_LIST_SUBSCRIBE_PER_MINUTE", default = 5)]
    pub subscribe_per_minute: u32,
    /// How many days a confirmation link works.
    #[env("MAILING_LIST_CONFIRM_EXPIRES_DAYS", default = 7)]
    pub confirm_expires_days: u32,
    /// The least time, in minutes, between two confirmation emails to one pending address.
    #[env("MAILING_LIST_CONFIRM_RESEND_MINUTES", default = 10)]
    pub confirm_resend_minutes: u32,
    /// The subject of the confirmation email. `{list}` becomes the list's name.
    #[env("MAILING_LIST_CONFIRM_SUBJECT", default = "Confirm your subscription to {list}".to_owned())]
    pub confirm_subject: String,
    /// How many campaign emails go out a second, across every worker. `0` means no limit.
    #[env("MAILING_LIST_PER_SECOND", default = 10)]
    pub per_second: u32,
    /// The Mailchimp API key, for lists declared with `List::mailchimp`. It ends in the account's
    /// data center, as in `0123abc-us21`.
    #[env("MAILCHIMP_API_KEY")]
    pub mailchimp_api_key: Option<String>,
    /// How many days an unconfirmed subscription is kept before `mailing-list:prune` deletes it.
    #[env("MAILING_LIST_PRUNE_PENDING_DAYS", default = 30)]
    pub prune_pending_days: u32,
}

pub(crate) fn config() -> MailingListConfig {
    laravel::config().section::<MailingListConfig>().clone()
}
