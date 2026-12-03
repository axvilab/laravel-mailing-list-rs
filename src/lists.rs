//! The lists an application declares, and what you do with them.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::campaigns::CampaignDraft;
use crate::email::Email;
use crate::local;
use crate::models::Status;

/// Where a list keeps its subscribers.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Driver {
    /// In the application's database. The package confirms, sends and unsubscribes.
    Local,
    /// In a Mailchimp audience. Mailchimp confirms and sends; the package adds, reads and removes
    /// members.
    #[cfg(feature = "mailchimp")]
    Mailchimp {
        /// The audience id, from the audience's settings in Mailchimp.
        audience: String,
    },
}

/// A list as the application declares it in `MailingListServiceProvider::list`.
#[derive(Clone, Debug)]
pub struct ListConfig {
    /// The key, such as `blog`.
    pub key: String,
    /// The name people see, such as `AxVi blog`. Defaults to the key.
    pub name: String,
    /// Where its subscribers live.
    pub driver: Driver,
}

/// A list's settings before it gets its key: `List::local().name("Blog")`.
#[derive(Clone, Debug)]
pub struct List {
    name: Option<String>,
    driver: Driver,
}

impl List {
    /// A list kept in the application's database.
    #[must_use]
    pub fn local() -> Self {
        Self {
            name: None,
            driver: Driver::Local,
        }
    }

    /// A list kept in the Mailchimp audience `audience`. Needs `MAILCHIMP_API_KEY`.
    #[cfg(feature = "mailchimp")]
    #[must_use]
    pub fn mailchimp(audience: impl Into<String>) -> Self {
        Self {
            name: None,
            driver: Driver::Mailchimp {
                audience: audience.into(),
            },
        }
    }

    /// The name people see in emails and on the package's pages.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub(crate) fn into_config(self, key: String) -> ListConfig {
        ListConfig {
            name: self.name.unwrap_or_else(|| key.clone()),
            key,
            driver: self.driver,
        }
    }
}

/// Every declared list, by key. Registered by the service provider.
#[derive(Clone, Debug, Default)]
pub(crate) struct Lists(pub(crate) Arc<BTreeMap<String, ListConfig>>);

/// The list declared as `key`.
///
/// # Errors
///
/// When no list has that key.
pub async fn get(key: &str) -> laravel::Result<ListHandle> {
    let lists = laravel::resolve::<Lists>().await?;
    let config = lists
        .0
        .get(key)
        .cloned()
        .ok_or_else(|| laravel::Error::msg(format!("there is no mailing list `{key}`")))?;
    Ok(ListHandle { config })
}

/// Who wants to subscribe, and the record of their consent.
#[derive(Clone, Debug)]
pub struct Subscription {
    pub(crate) email: String,
    pub(crate) name: Option<String>,
    pub(crate) locale: Option<String>,
    pub(crate) source: Option<String>,
    pub(crate) ip: Option<String>,
}

impl Subscription {
    /// A subscription for `email`.
    #[must_use]
    pub fn new(email: impl Into<String>) -> Self {
        Self {
            email: email.into(),
            name: None,
            locale: None,
            source: None,
            ip: None,
        }
    }

    /// The person's name.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The language they read, such as `en`.
    #[must_use]
    pub fn locale(mut self, locale: impl Into<String>) -> Self {
        self.locale = Some(locale.into());
        self
    }

    /// Where they subscribed, such as `footer-form`. Kept as part of the consent record.
    #[must_use]
    pub fn source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }

    /// The IP address they subscribed from. Kept as part of the consent record.
    #[must_use]
    pub fn ip(mut self, ip: impl Into<String>) -> Self {
        self.ip = Some(ip.into());
        self
    }
}

/// What a subscribe call did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subscribed {
    /// The person has to confirm: a confirmation email is on its way (or was sent a moment ago).
    Pending,
    /// The person was already subscribed. Nothing was sent.
    AlreadySubscribed,
}

/// One declared list. Get it with [`get`].
#[derive(Clone, Debug)]
pub struct ListHandle {
    config: ListConfig,
}

impl ListHandle {
    /// The list's settings.
    #[must_use]
    pub fn config(&self) -> &ListConfig {
        &self.config
    }

    /// Starts a campaign for this list: add a body with `markdown` or `html`, then `create` it as a
    /// draft and `send` it. Only `local` lists send campaigns.
    pub fn campaign(&self, subject: impl Into<String>) -> CampaignDraft {
        CampaignDraft::new(self.config.clone(), subject.into())
    }

    /// Starts a subscription: the person gets an email with a link to confirm it.
    ///
    /// Asking again while the subscription waits for confirmation resends the email, at most once
    /// every `MAILING_LIST_CONFIRM_RESEND_MINUTES`. An address on the suppression list gets
    /// `Pending` and no email, so the answer doesn't reveal the suppression list.
    ///
    /// # Errors
    ///
    /// When the address is invalid, or the database or the queue fails.
    pub async fn subscribe(&self, subscription: Subscription) -> laravel::Result<Subscribed> {
        let email = Email::parse(&subscription.email)?;
        match &self.config.driver {
            Driver::Local => local::subscribe(&self.config, &email, subscription).await,
            #[cfg(feature = "mailchimp")]
            Driver::Mailchimp { audience } => crate::mailchimp::subscribe(audience, &email, subscription).await,
        }
    }

    /// Takes the address off the list. Doing it twice is fine.
    ///
    /// # Errors
    ///
    /// When the address is invalid or the database fails.
    pub async fn unsubscribe(&self, email: &str) -> laravel::Result<()> {
        let email = Email::parse(email)?;
        match &self.config.driver {
            Driver::Local => local::unsubscribe(&self.config, &email).await,
            #[cfg(feature = "mailchimp")]
            Driver::Mailchimp { audience } => crate::mailchimp::unsubscribe(audience, &email).await,
        }
    }

    /// Where the address stands on the list, or `None` if it was never on it.
    ///
    /// # Errors
    ///
    /// When the address is invalid or the database fails.
    pub async fn status(&self, email: &str) -> laravel::Result<Option<Status>> {
        let email = Email::parse(email)?;
        match &self.config.driver {
            Driver::Local => local::status(&self.config, &email).await,
            #[cfg(feature = "mailchimp")]
            Driver::Mailchimp { audience } => crate::mailchimp::status(audience, &email).await,
        }
    }

    /// Whether the address gets the list's campaigns: subscribed and confirmed.
    ///
    /// # Errors
    ///
    /// When the address is invalid or the database fails.
    pub async fn is_subscribed(&self, email: &str) -> laravel::Result<bool> {
        Ok(self.status(email).await? == Some(Status::Subscribed))
    }

    /// Erases the address from the list with its consent record, as a GDPR erasure request asks.
    ///
    /// # Errors
    ///
    /// When the address is invalid or the database fails.
    pub async fn forget(&self, email: &str) -> laravel::Result<()> {
        let email = Email::parse(email)?;
        match &self.config.driver {
            Driver::Local => local::forget(&self.config, &email).await,
            #[cfg(feature = "mailchimp")]
            Driver::Mailchimp { audience } => crate::mailchimp::forget(audience, &email).await,
        }
    }
}
