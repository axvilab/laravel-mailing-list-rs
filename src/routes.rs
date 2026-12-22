//! The package's pages: the subscribe form's target, the confirmation link, and the unsubscribe
//! link with its one-click form. The handlers are public, so an application can link to them with
//! `laravel::url::route` or register them on routes of its own.

use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::lang;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use laravel::view::{data, view};
use serde::{Deserialize, Serialize};

use crate::config::MailingListConfig;
use crate::email::Email;
use crate::lists::{self, Subscribed, Subscription};
use crate::local;
use crate::models::{Status, Subscriber};

/// Registers the routes under `config.prefix`.
pub(crate) fn register(route: &mut Router, config: &MailingListConfig) {
    let prefix = format!("/{}", config.prefix.trim_matches('/'));
    route.prefix(&prefix).group(|route| {
        if config.subscribe_route {
            route
                .post("/{list}/subscribe", subscribe)
                .middleware(Throttle::per_minute(config.subscribe_per_minute).bucket("mailing-list-subscribe"));
        }
        route.get("/confirm/{subscriber}", confirm);
        route.get("/unsubscribe/{subscriber}", unsubscribe_page);
        // Gmail and Yahoo POST here from their servers (RFC 8058 one-click unsubscribe), without a
        // session or a CSRF token. The signature in the URL is what protects it.
        route
            .post("/unsubscribe/{subscriber}", unsubscribe)
            .without_middleware::<PreventRequestForgery>();
    });
}

/// What a subscribe form sends.
#[laravel::input]
#[validate(anyone)]
pub struct SubscribeForm {
    #[validate(required, email, max_length(254))]
    email: String,
    #[validate(max_length(100))]
    name: Option<String>,
    #[validate(max_length(100))]
    source: Option<String>,
}

#[derive(Deserialize)]
pub struct ListParams {
    list: String,
}

#[derive(Serialize)]
struct SubscribeAnswer {
    status: &'static str,
    message: String,
}

/// `POST /{prefix}/{list}/subscribe`: starts a subscription. Answers JSON to clients that want it,
/// an HTML fragment to htmx, and a redirect back with the `mailing_list_status` flash to the rest.
///
/// # Errors
///
/// When the database, the queue or the view fails.
pub async fn subscribe(
    Params(params): Params<ListParams>,
    input: ValidRequest<SubscribeForm>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let Ok(list) = lists::get(&params.list).await else {
        return Err(laravel::abort(404));
    };
    // The `email` rule takes `ann@localhost`, a list doesn't
    if Email::parse(&form.email).is_err() {
        invalid!(email => lang::get!("The :attribute field must be a valid email address.", attribute = lang::get!("email")));
    }
    let mut subscription = Subscription::new(form.email).ip(request.ip().to_string());
    if let Some(name) = form.name {
        subscription = subscription.name(name);
    }
    if let Some(source) = form.source {
        subscription = subscription.source(source);
    }
    let outcome = list.subscribe(subscription).await?;
    let (status, message) = match outcome {
        Subscribed::Pending => (
            "pending",
            lang::get!("Almost there: check your inbox and confirm your subscription."),
        ),
        Subscribed::AlreadySubscribed => ("subscribed", lang::get!("You're already subscribed.")),
    };

    if request.wants_json() {
        return Ok(Json(SubscribeAnswer { status, message }).into_response());
    }
    if request.header("hx-request").is_some() {
        return Ok(view("mailing-list::subscribed", data! { status, message }).into_response());
    }
    Ok(Redirect::back().with("mailing_list_status", message).into_response())
}

/// `GET /{prefix}/confirm/{subscriber}`, signed and temporary: confirms the subscription.
///
/// The signature is checked before the subscriber is looked up, so guessing ids gets `403`, never
/// a hint whether a subscriber exists.
///
/// # Errors
///
/// When the database, the queue or the view fails.
pub async fn confirm(Params(id): Params<i64>, request: Request) -> laravel::Result<Response> {
    if !request.has_valid_signature() {
        return Ok(view(
            "mailing-list::confirm-expired",
            data! { locale => locale(), list => None::<String> },
        )
        .into_response()
        .with_status(StatusCode::FORBIDDEN));
    }
    let subscriber = Subscriber::find_or_fail(id).await?;
    let list = list_name(&subscriber).await;
    let subscriber = local::confirm(subscriber).await?;
    Ok(view(
        "mailing-list::confirmed",
        data! { locale => locale(), list, email => subscriber.email },
    )
    .into_response())
}

/// `GET /{prefix}/unsubscribe/{subscriber}`, signed: asks before unsubscribing, because mail
/// scanners open the links in emails and must not unsubscribe anyone.
///
/// # Errors
///
/// When the database, the queue or the view fails.
pub async fn unsubscribe_page(Params(id): Params<i64>, request: Request) -> laravel::Result<Response> {
    laravel::abort_unless(request.has_valid_signature(), 403)?;
    let subscriber = Subscriber::find_or_fail(id).await?;
    let list = list_name(&subscriber).await;
    let unsubscribed = subscriber.status == Status::Unsubscribed;
    let action = request.full_url();
    Ok(view(
        "mailing-list::unsubscribe",
        data! { locale => locale(), list, email => subscriber.email, unsubscribed, action },
    )
    .into_response())
}

/// `POST /{prefix}/unsubscribe/{subscriber}`, signed: unsubscribes. Gmail's and Yahoo's
/// "Unsubscribe" button lands here too.
///
/// # Errors
///
/// When the database, the queue or the view fails.
pub async fn unsubscribe(Params(id): Params<i64>, request: Request) -> laravel::Result<Response> {
    laravel::abort_unless(request.has_valid_signature(), 403)?;
    let subscriber = Subscriber::find_or_fail(id).await?;
    let list = list_name(&subscriber).await;
    let subscriber = local::leave(subscriber).await?;
    Ok(view(
        "mailing-list::unsubscribed",
        data! { locale => locale(), list, email => subscriber.email },
    )
    .into_response())
}

/// The current language as HTML writes it, such as `pt-BR`.
fn locale() -> String {
    lang::locale().replace('_', "-")
}

/// The list's name for people, or its key when the application no longer declares it.
async fn list_name(subscriber: &Subscriber) -> String {
    match lists::get(&subscriber.list).await {
        Ok(list) => list.config().name.clone(),
        Err(_) => subscriber.list.clone(),
    }
}
