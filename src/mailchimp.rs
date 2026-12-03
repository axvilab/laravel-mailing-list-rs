//! The `mailchimp` driver: subscribers live in a Mailchimp audience, and Mailchimp sends the
//! confirmation and the campaigns. Marketing API 3.0 through Laravel's HTTP client, so
//! `client::fake()` answers it in tests.

use laravel::http::client::{self, Backoff, Error, PendingRequest, Response};
use laravel::prelude::*;
use md5::{Digest, Md5};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::config::config;
use crate::email::Email;
use crate::lists::{Subscribed, Subscription};
use crate::models::Status;

/// Mailchimp answers a `PUT` or `GET` on a member with these statuses.
#[derive(Deserialize)]
struct Member {
    status: String,
}

pub(crate) async fn subscribe(
    audience: &str,
    email: &Email,
    subscription: Subscription,
) -> laravel::Result<Subscribed> {
    if status(audience, email).await? == Some(Status::Subscribed) {
        return Ok(Subscribed::AlreadySubscribed);
    }
    let mut body = Map::new();
    body.insert("email_address".into(), json!(email.as_str()));
    // `pending` makes Mailchimp send its own confirmation email, for new members and for people
    // who come back after unsubscribing.
    body.insert("status".into(), json!("pending"));
    body.insert("status_if_new".into(), json!("pending"));
    if let Some(name) = subscription.name {
        body.insert("merge_fields".into(), json!({ "FNAME": name }));
    }
    if let Some(locale) = subscription.locale {
        body.insert("language".into(), json!(locale));
    }
    if let Some(ip) = subscription.ip {
        body.insert("ip_signup".into(), json!(ip));
    }
    let response = send(
        api()?
            .put(member_path())
            .url_parameters(member(audience, email))
            .json(Value::Object(body)),
    )
    .await?;
    expect_success(&response, "subscribe")?;
    Ok(Subscribed::Pending)
}

pub(crate) async fn unsubscribe(audience: &str, email: &Email) -> laravel::Result<()> {
    let response = send(
        api()?
            .patch(member_path())
            .url_parameters(member(audience, email))
            .json(json!({ "status": "unsubscribed" })),
    )
    .await?;
    if response.status() == 404 {
        return Ok(());
    }
    expect_success(&response, "unsubscribe")
}

pub(crate) async fn status(audience: &str, email: &Email) -> laravel::Result<Option<Status>> {
    let response = send(api()?.get(member_path()).url_parameters(member(audience, email))).await?;
    if response.status() == 404 {
        return Ok(None);
    }
    expect_success(&response, "read")?;
    let member: Member = response.json()?;
    Ok(match member.status.as_str() {
        "subscribed" => Some(Status::Subscribed),
        "pending" => Some(Status::Pending),
        "unsubscribed" | "cleaned" | "archived" => Some(Status::Unsubscribed),
        _ => None,
    })
}

/// Deletes the member for good, as a GDPR erasure asks. Mailchimp then refuses to add the address
/// again through the API; the person has to use a Mailchimp signup form.
pub(crate) async fn forget(audience: &str, email: &Email) -> laravel::Result<()> {
    let response = send(
        api()?
            .post("/lists/{audience}/members/{member}/actions/delete-permanent")
            .url_parameters(member(audience, email)),
    )
    .await?;
    if response.status() == 404 {
        return Ok(());
    }
    expect_success(&response, "forget")
}

fn member_path() -> &'static str {
    "/lists/{audience}/members/{member}"
}

fn member(audience: &str, email: &Email) -> [(&'static str, String); 2] {
    [("audience", audience.to_owned()), ("member", subscriber_hash(email))]
}

/// Mailchimp's member id: the MD5 of the lowercased address, in hex.
fn subscriber_hash(email: &Email) -> String {
    use std::fmt::Write;

    let mut hex = String::with_capacity(32);
    for byte in Md5::digest(email.as_str().as_bytes()) {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// The API with the key from `MAILCHIMP_API_KEY`. The key ends in its data center, as in
/// `0123abc-us21`, which picks the host.
fn api() -> laravel::Result<PendingRequest> {
    let key = config()
        .mailchimp_api_key
        .filter(|key| !key.is_empty())
        .ok_or_else(|| laravel::Error::msg("set MAILCHIMP_API_KEY to use a Mailchimp mailing list"))?;
    let Some((_, data_center)) = key.rsplit_once('-') else {
        return Err(laravel::Error::msg(
            "MAILCHIMP_API_KEY should end in its data center, as in `0123abc-us21`",
        ));
    };
    if data_center.is_empty() || !data_center.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(laravel::Error::msg("MAILCHIMP_API_KEY has an invalid data center"));
    }
    Ok(client::base_url(format!("https://{data_center}.api.mailchimp.com/3.0"))
        .basic_auth("laravel-mailing-list", &key)
        .accept_json()
        .timeout(10.seconds())
        // Mailchimp answers 429 when a key has too many requests at once, and 5xx when it has a
        // bad moment: wait and try again. A 4xx is an answer, not a hiccup.
        .retry(3, Backoff::exponential(250.milliseconds()))
        .retry_when(|error, _| match error {
            Error::Connection(_) => true,
            Error::Status(response) => response.status() == 429 || response.server_error(),
            _ => false,
        }))
}

/// Sends the request and returns the response whatever its status, so each call decides what a
/// `404` means.
async fn send(request: PendingRequest) -> laravel::Result<Response> {
    match request.await {
        Ok(response) => Ok(response),
        Err(Error::Status(response)) => Ok(*response),
        Err(error) => Err(laravel::Error::msg(format!("Mailchimp didn't answer: {error}"))),
    }
}

/// Turns an error answer into an error that quotes Mailchimp's explanation.
fn expect_success(response: &Response, action: &str) -> laravel::Result<()> {
    if response.successful() {
        return Ok(());
    }
    let detail = response
        .json::<Value>()
        .ok()
        .and_then(|body| {
            let title = body["title"].as_str().unwrap_or_default().to_owned();
            let detail = body["detail"].as_str().unwrap_or_default().to_owned();
            let both = format!("{title}: {detail}");
            (!title.is_empty() || !detail.is_empty()).then_some(both)
        })
        .unwrap_or_else(|| response.text().chars().take(300).collect());
    Err(laravel::Error::msg(format!(
        "Mailchimp refused to {action} ({}): {detail}",
        response.status()
    )))
}

#[cfg(test)]
mod tests {
    use super::subscriber_hash;
    use crate::email::Email;

    #[test]
    fn hashes_the_lowercased_address() {
        // Mailchimp's documented example.
        let email = Email::parse("Urist.McVankab@freddiesjokes.com").unwrap();
        assert_eq!(subscriber_hash(&email), "62eeb292278cc15f5817cb78f7790b08");
    }
}
