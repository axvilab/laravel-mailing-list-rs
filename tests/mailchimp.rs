#![cfg(feature = "mailchimp")]

mod support;

use laravel::http::Method;
use laravel::http::client::{self, Request};
use laravel::mail;
use laravel::testing::prelude::*;
use laravel_mailing_list::models::{Status, Subscriber};
use laravel_mailing_list::{Subscribed, Subscription, lists};
use serde_json::json;

/// Ann's member URL: the MD5 of `ann@example.com` on the audience `aud123`.
const ANN: &str = "https://us21.api.mailchimp.com/3.0/lists/aud123/members/257c57037d384ae37ea27a07e8a01665";

fn member(status: &str) -> serde_json::Value {
    json!({ "email_address": "ann@example.com", "status": status })
}

#[tokio::test]
async fn subscribes_new_members_as_pending() -> laravel::Result<()> {
    let app = support::mailchimp_app(&[]).await;
    let (http, mail) = app
        .scope(async || {
            let http = client::fake().with("*", |request: &Request| {
                if request.method() == Method::GET {
                    client::response()
                        .status(404)
                        .json(json!({ "title": "Resource Not Found" }))
                } else {
                    client::response().json(member("pending"))
                }
            });
            (http, mail::fake())
        })
        .await;

    app.scope(async || {
        let product = lists::get("product").await?;
        let outcome = product
            .subscribe(
                Subscription::new("Ann@Example.com")
                    .name("Ann")
                    .locale("uk")
                    .ip("203.0.113.7"),
            )
            .await?;
        assert_eq!(outcome, Subscribed::Pending);
        assert_eq!(Subscriber::query().count().await?, 0, "nothing is stored locally");
        Ok::<_, laravel::Error>(())
    })
    .await?;

    http.assert_sent(|request| {
        request.method() == Method::PUT
            && request.url() == ANN
            && request
                .header("authorization")
                .is_some_and(|auth| auth.starts_with("Basic "))
            && request.data()["email_address"] == "ann@example.com"
            && request.data()["status"] == "pending"
            && request.data()["status_if_new"] == "pending"
            && request.data()["merge_fields"]["FNAME"] == "Ann"
            && request.data()["language"] == "uk"
            && request.data()["ip_signup"] == "203.0.113.7"
    });
    mail.assert_nothing_sent();
    Ok(())
}

#[tokio::test]
async fn reads_statuses_and_leaves_subscribed_members_alone() -> laravel::Result<()> {
    let app = support::mailchimp_app(&[]).await;
    let http = app
        .scope(async || {
            client::fake().with(
                "*",
                client::sequence()
                    .push(member("subscribed"))
                    .push(member("subscribed"))
                    .push(member("pending"))
                    .push(member("cleaned"))
                    .push(client::response().status(404).json(json!({}))),
            )
        })
        .await;
    app.scope(async || {
        let product = lists::get("product").await?;
        assert_eq!(
            product.subscribe(Subscription::new("ann@example.com")).await?,
            Subscribed::AlreadySubscribed
        );
        assert!(product.is_subscribed("ann@example.com").await?);
        assert_eq!(product.status("ann@example.com").await?, Some(Status::Pending));
        assert_eq!(product.status("ann@example.com").await?, Some(Status::Unsubscribed));
        assert_eq!(product.status("ann@example.com").await?, None);
        Ok::<_, laravel::Error>(())
    })
    .await?;
    http.assert_not_sent(|request| request.method() == Method::PUT);
    Ok(())
}

#[tokio::test]
async fn unsubscribes_and_forgets() -> laravel::Result<()> {
    let app = support::mailchimp_app(&[]).await;
    let http = app
        .scope(async || {
            client::fake().with(
                "*",
                client::sequence()
                    .push(member("unsubscribed"))
                    .push(client::response().status(404).json(json!({})))
                    .push(204)
                    .push(client::response().status(404).json(json!({}))),
            )
        })
        .await;
    app.scope(async || {
        let product = lists::get("product").await?;
        product.unsubscribe("ann@example.com").await?;
        product.unsubscribe("ann@example.com").await?;
        product.forget("ann@example.com").await?;
        product.forget("ann@example.com").await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    http.assert_sent(|request| {
        request.method() == Method::PATCH && request.url() == ANN && request.data()["status"] == "unsubscribed"
    });
    http.assert_sent(|request| {
        request.method() == Method::POST && request.url() == format!("{ANN}/actions/delete-permanent")
    });
    http.assert_sent_count(4);
    Ok(())
}

#[tokio::test]
async fn retries_hiccups_but_not_answers() -> laravel::Result<()> {
    let app = support::mailchimp_app(&[]).await;
    let http = app
        .scope(async || {
            client::fake().with(
                "*",
                client::sequence()
                    .push(503)
                    .push(
                        client::response()
                            .status(429)
                            .json(json!({ "title": "Too Many Requests" })),
                    )
                    .push(member("subscribed"))
                    .push(client::response().status(404).json(json!({})))
                    .push(client::response().status(400).json(json!({
                        "title": "Forgotten Email Not Subscribed",
                        "detail": "ann@example.com was permanently deleted and cannot be re-imported.",
                    }))),
            )
        })
        .await;
    app.scope(async || {
        let product = lists::get("product").await?;
        assert!(
            product.is_subscribed("ann@example.com").await?,
            "two hiccups, then an answer"
        );

        let error = product
            .subscribe(Subscription::new("ann@example.com"))
            .await
            .expect_err("Mailchimp refuses")
            .to_string();
        assert!(error.contains("Forgotten Email Not Subscribed"), "{error}");
        assert!(error.contains("400"), "{error}");
        Ok::<_, laravel::Error>(())
    })
    .await?;
    http.assert_sent_count(5);
    Ok(())
}

#[tokio::test]
async fn the_subscribe_route_and_what_mailchimp_lists_cant_do() -> laravel::Result<()> {
    let app = support::mailchimp_app(&[]).await;
    let http = app
        .scope(async || {
            client::fake().with("*", |request: &Request| {
                if request.method() == Method::GET {
                    client::response().status(404).json(json!({}))
                } else {
                    client::response().json(member("pending"))
                }
            })
        })
        .await;
    app.post("/mailing-list/product/subscribe")
        .json(json!({ "email": "ann@example.com", "name": "Ann" }))
        .await
        .assert_ok()
        .assert_json_path("status", "pending");
    http.assert_sent(|request| request.method() == Method::PUT && request.data()["ip_signup"] == "127.0.0.1");

    app.scope(async || {
        let error = lists::get("product")
            .await?
            .campaign("Hello")
            .markdown("Hi")
            .create()
            .await
            .expect_err("no campaigns on Mailchimp lists")
            .to_string();
        assert!(error.contains("another service"), "{error}");
        Ok::<_, laravel::Error>(())
    })
    .await
}

#[tokio::test]
async fn a_missing_or_malformed_key_says_so() -> laravel::Result<()> {
    for (key, expected) in [("", "set MAILCHIMP_API_KEY"), ("nodatacenter", "data center")] {
        let app = support::mailchimp_app(&[("MAILCHIMP_API_KEY", key)]).await;
        let http = app.scope(async || client::fake()).await;
        app.scope(async || {
            let error = lists::get("product")
                .await?
                .status("ann@example.com")
                .await
                .expect_err("no key")
                .to_string();
            assert!(error.contains(expected), "{error}");
            Ok::<_, laravel::Error>(())
        })
        .await?;
        http.assert_nothing_sent();
    }
    Ok(())
}
