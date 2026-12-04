//! Mailing lists for [Laravel Rust](https://crates.io/crates/laravel-rust): double opt-in
//! subscriptions with a consent record, one-click unsubscribe, and a suppression list, kept in your
//! own database.
//!
//! Declare your lists in `src/app.rs` and run `laravel migrate`:
//!
//! ```no_run
//! use laravel::Application;
//! use laravel_mailing_list::{List, MailingListServiceProvider};
//!
//! # let _ =
//! Application::configure().with_providers(|providers| {
//!     providers.add(MailingListServiceProvider::new().list("blog", List::local().name("AxVi blog")));
//! })
//! # ;
//! ```
//!
//! Then a form that posts `email` to `/mailing-list/blog/subscribe` starts a subscription, and
//! code does the same with [`lists::get`]:
//!
//! ```no_run
//! # async fn run() -> laravel::Result<()> {
//! use laravel_mailing_list::{Subscription, lists};
//!
//! let blog = lists::get("blog").await?;
//! blog.subscribe(Subscription::new("ann@example.com").name("Ann").source("footer")).await?;
//! # Ok(())
//! # }
//! ```

mod campaigns;
mod commands;
mod config;
mod email;
pub mod events;
pub mod lists;
mod local;
#[cfg(feature = "mailchimp")]
mod mailchimp;
pub mod models;
mod render;
mod routes;
#[cfg(feature = "template-engine")]
pub mod templates;
pub mod transfer;

use std::collections::BTreeMap;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

pub use crate::campaigns::{CampaignDraft, CampaignMail, PrepareCampaign, SendDeliveries, Stats};
pub use crate::config::MailingListConfig;
pub use crate::email::Email;
pub use crate::lists::{Driver, List, ListConfig, ListHandle, Subscribed, Subscription};
pub use crate::local::ConfirmSubscription;
pub use crate::routes::{SubscribeForm, confirm, subscribe, unsubscribe, unsubscribe_page};

use crate::lists::Lists;

/// Adds the package's settings, tables, pages and emails, and the lists you declare.
#[derive(Clone, Debug, Default)]
pub struct MailingListServiceProvider {
    lists: BTreeMap<String, ListConfig>,
    #[cfg(feature = "template-engine")]
    template_engine: bool,
}

impl MailingListServiceProvider {
    /// The provider with no lists yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Declares the list `key`, such as `blog`. The key goes in URLs and in the database, so keep it
    /// short and stable: letters, digits, `-` and `_`.
    ///
    /// # Panics
    ///
    /// When `key` is empty, longer than 64 characters, has other characters, or is declared twice.
    #[must_use]
    pub fn list(mut self, key: impl Into<String>, list: List) -> Self {
        let key = key.into();
        assert!(
            !key.is_empty()
                && key.len() <= 64
                && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
            "the mailing list key `{key}` must be 1 to 64 letters, digits, `-` or `_`"
        );
        assert!(
            !self.lists.contains_key(&key),
            "the mailing list `{key}` is declared twice"
        );
        self.lists.insert(key.clone(), list.into_config(key));
        self
    }
}

impl MailingListServiceProvider {
    /// Sends the confirmation email from laravel-template-engine whenever an active
    /// `mailing-list.confirm` template exists, in the subscriber's language. Register
    /// `TemplateEngineServiceProvider` too.
    #[cfg(feature = "template-engine")]
    #[must_use]
    pub fn with_template_engine(mut self) -> Self {
        self.template_engine = true;
        self
    }
}

/// Whether the application asked for the template engine with `with_template_engine`.
#[cfg(feature = "template-engine")]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct UseTemplateEngine(pub(crate) bool);

laravel::db::migrations!(fn migrations = "database/migrations");

impl ServiceProvider for MailingListServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
        app.migrations().add(migrations());
        app.views()
            .namespace("mailing-list", laravel::embed!("resources/views"));
        app.instance(Lists(Arc::new(self.lists.clone())));
        #[cfg(feature = "template-engine")]
        app.instance(UseTemplateEngine(self.template_engine));
        let config = app.config().section::<MailingListConfig>().clone();
        app.routing().web(move |route| routes::register(route, &config));
    }
}
