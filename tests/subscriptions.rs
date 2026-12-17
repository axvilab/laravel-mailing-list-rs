mod support;

use laravel::config::database::ConnectionConfig;
use laravel::event;
use laravel::mail::{self, MailFake};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_mailing_list::events::{Confirmed, SubscriptionRequested, Unsubscribed};
use laravel_mailing_list::models::{Status, Subscriber, Suppression, SuppressionReason};
use laravel_mailing_list::{ConfirmSubscription, Subscribed, Subscription, lists};
use serde_json::json;

use crate::support::on_each_database;

/// The confirmation link of the last confirmation email queued to `email`.
fn confirm_link(mail: &MailFake, email: &str) -> String {
    let queued = mail.queued::<ConfirmSubscription>();
    let last = queued
        .iter()
        .rev()
        .find(|queued| queued.has_to(email))
        .expect("a confirmation email");
    last.mailable().url.clone()
}

/// An unsubscribe link, signed the way campaign emails sign it.
fn unsubscribe_link(subscriber_id: i64) -> laravel::Result<String> {
    laravel::url::signed_route(laravel_mailing_list::unsubscribe, subscriber_id)
}

async fn subscribe_confirm_and_leave(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let (mail, events) = app.scope(async || (mail::fake(), event::fake())).await;

    let link = app
        .scope(async || {
            let blog = lists::get("blog").await?;
            let outcome = blog
                .subscribe(
                    Subscription::new("  Ann@Example.com ")
                        .name("Ann")
                        .source("footer")
                        .ip("203.0.113.7"),
                )
                .await?;
            assert_eq!(outcome, Subscribed::Pending);
            assert_eq!(blog.status("ann@example.com").await?, Some(Status::Pending));
            assert!(!blog.is_subscribed("ann@example.com").await?);

            let subscriber = Subscriber::first_where(Subscriber::email.eq("ann@example.com"))
                .await?
                .expect("the row");
            assert_eq!(subscriber.list, "blog");
            assert_eq!(subscriber.name.as_deref(), Some("Ann"));
            assert_eq!(subscriber.consent_source.as_deref(), Some("footer"));
            assert_eq!(subscriber.consent_ip.as_deref(), Some("203.0.113.7"));
            assert!(subscriber.confirmation_sent_at.is_some());
            Ok::<_, laravel::Error>(confirm_link(&mail, "ann@example.com"))
        })
        .await?;

    mail.assert_queued_where::<ConfirmSubscription>(|queued| {
        queued.has_to("ann@example.com")
            && queued.subject() == "Confirm your subscription to AxVi blog"
            && queued
                .html()
                .is_some_and(|html| html.contains("Hi Ann") && html.contains("Confirm subscription"))
    });
    events.assert_dispatched::<SubscriptionRequested>();

    app.get(&link)
        .await
        .assert_ok()
        .assert_see("You're subscribed")
        .assert_see("AxVi blog");
    app.get(&link).await.assert_ok().assert_see("You're subscribed");
    events.assert_dispatched_times::<Confirmed>(1);

    let id = app
        .scope(async || {
            let blog = lists::get("blog").await?;
            assert!(blog.is_subscribed("ANN@example.com").await?);
            let subscriber = Subscriber::first_where(Subscriber::email.eq("ann@example.com"))
                .await?
                .expect("the row");
            assert!(subscriber.confirmed_at.is_some());
            Ok::<_, laravel::Error>(subscriber.id)
        })
        .await?;

    // Opening the link only asks; a mail scanner that follows links unsubscribes no one.
    let unsubscribe = app.scope(async || unsubscribe_link(id)).await?;
    app.get(&unsubscribe)
        .await
        .assert_ok()
        .assert_see("Unsubscribe from AxVi blog?");
    app.scope(async || {
        assert!(lists::get("blog").await?.is_subscribed("ann@example.com").await?);
        Ok::<_, laravel::Error>(())
    })
    .await?;

    // The one-click POST comes from Gmail's servers: cross-site, no session, no CSRF token.
    app.post(&unsubscribe)
        .header("origin", "https://mail.google.com")
        .header("sec-fetch-site", "cross-site")
        .await
        .assert_ok()
        .assert_see("You're unsubscribed");
    app.post(&unsubscribe).await.assert_ok();
    events.assert_dispatched_times::<Unsubscribed>(1);
    app.scope(async || {
        let blog = lists::get("blog").await?;
        assert_eq!(blog.status("ann@example.com").await?, Some(Status::Unsubscribed));
        Ok::<_, laravel::Error>(())
    })
    .await?;
    app.get(&unsubscribe)
        .await
        .assert_ok()
        .assert_see("You're unsubscribed");

    // Coming back takes a new confirmation.
    app.scope(async || {
        let blog = lists::get("blog").await?;
        assert_eq!(
            blog.subscribe(Subscription::new("ann@example.com")).await?,
            Subscribed::Pending
        );
        assert_eq!(blog.status("ann@example.com").await?, Some(Status::Pending));
        Ok::<_, laravel::Error>(())
    })
    .await?;
    mail.assert_queued_times::<ConfirmSubscription>(2);
    Ok(())
}

async fn links_must_be_signed_and_fresh(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let mail = app.scope(async || mail::fake()).await;
    let link = app
        .scope(async || {
            lists::get("blog")
                .await?
                .subscribe(Subscription::new("bob@example.com"))
                .await?;
            Ok::<_, laravel::Error>(confirm_link(&mail, "bob@example.com"))
        })
        .await?;

    let tampered = link.replace("/confirm/1?", "/confirm/2?");
    app.get(&tampered).await.assert_status(403);
    app.get(link.replace("/confirm/1?", "/confirm/999?"))
        .await
        .assert_status(403);
    let unsigned = link.split('?').next().expect("a path").to_owned();
    app.get(&unsigned).await.assert_status(403).assert_see("expired");

    app.travel(8.days());
    app.get(&link)
        .await
        .assert_status(403)
        .assert_see("This link has expired");
    app.scope(async || {
        let blog = lists::get("blog").await?;
        assert_eq!(blog.status("bob@example.com").await?, Some(Status::Pending));
        Ok::<_, laravel::Error>(())
    })
    .await?;

    app.get("/mailing-list/unsubscribe/1").await.assert_status(403);
    app.post("/mailing-list/unsubscribe/1").await.assert_status(403);
    Ok(())
}

async fn repeated_requests_dont_spam(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let mail = app.scope(async || mail::fake()).await;
    app.scope(async || {
        let blog = lists::get("blog").await?;
        blog.subscribe(Subscription::new("cat@example.com")).await?;
        blog.subscribe(Subscription::new("cat@example.com")).await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    mail.assert_queued_times::<ConfirmSubscription>(1);

    app.travel(11.minutes());
    let link = app
        .scope(async || {
            lists::get("blog")
                .await?
                .subscribe(Subscription::new("cat@example.com"))
                .await?;
            Ok::<_, laravel::Error>(confirm_link(&mail, "cat@example.com"))
        })
        .await?;
    mail.assert_queued_times::<ConfirmSubscription>(2);

    app.get(&link).await.assert_ok();
    app.scope(async || {
        let blog = lists::get("blog").await?;
        assert_eq!(
            blog.subscribe(Subscription::new("cat@example.com")).await?,
            Subscribed::AlreadySubscribed
        );
        Ok::<_, laravel::Error>(())
    })
    .await?;
    mail.assert_queued_times::<ConfirmSubscription>(2);
    Ok(())
}

async fn lists_are_separate(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let mail = app.scope(async || mail::fake()).await;
    app.scope(async || {
        let blog = lists::get("blog").await?;
        let news = lists::get("news").await?;
        blog.subscribe(Subscription::new("dan@example.com")).await?;
        assert_eq!(news.status("dan@example.com").await?, None);
        news.subscribe(Subscription::new("dan@example.com")).await?;
        news.unsubscribe("dan@example.com").await?;
        assert_eq!(blog.status("dan@example.com").await?, Some(Status::Pending));
        assert_eq!(news.status("dan@example.com").await?, Some(Status::Unsubscribed));
        assert_eq!(news.config().name, "news", "a list without a name shows its key");
        assert!(lists::get("nope").await.is_err());
        Ok::<_, laravel::Error>(())
    })
    .await?;
    mail.assert_queued_where::<ConfirmSubscription>(|queued| queued.subject() == "Confirm your subscription to news");
    Ok(())
}

async fn suppressed_addresses_get_nothing(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let mail = app.scope(async || mail::fake()).await;
    app.scope(async || {
        create!(Suppression {
            email: "eve@example.com",
            reason: SuppressionReason::Complaint,
        })
        .await?;
        let blog = lists::get("blog").await?;
        assert_eq!(
            blog.subscribe(Subscription::new("Eve@Example.com")).await?,
            Subscribed::Pending
        );
        assert_eq!(blog.status("eve@example.com").await?, None);
        Ok::<_, laravel::Error>(())
    })
    .await?;
    mail.assert_nothing_sent();
    Ok(())
}

async fn forget_erases_the_consent_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let _mail = app.scope(async || mail::fake()).await;
    app.scope(async || {
        let blog = lists::get("blog").await?;
        blog.subscribe(Subscription::new("fay@example.com").ip("198.51.100.1"))
            .await?;
        lists::get("news")
            .await?
            .subscribe(Subscription::new("fay@example.com"))
            .await?;
        blog.forget("fay@example.com").await?;
        blog.forget("fay@example.com").await?;
        assert_eq!(blog.status("fay@example.com").await?, None);
        assert_eq!(Subscriber::query().count().await?, 1, "the news subscription stays");
        assert!(blog.subscribe(Subscription::new("not an email")).await.is_err());
        Ok::<_, laravel::Error>(())
    })
    .await
}

async fn a_wrong_address_is_an_error_under_the_field(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;

    for email in ["not-an-email", "ann@localhost"] {
        app.post("/mailing-list/blog/subscribe")
            .json(json!({ "email": email }))
            .await
            .assert_status(422)
            .assert_json_path("errors.email.0", "The email field must be a valid email address.");
    }

    Ok(())
}

async fn the_subscribe_route(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let mail = app.scope(async || mail::fake()).await;

    app.post("/mailing-list/blog/subscribe")
        .from("/")
        .form([("email", "gus@example.com"), ("name", "Gus"), ("source", "footer")])
        .await
        .assert_redirect()
        .assert_session_has(
            "mailing_list_status",
            "Almost there: check your inbox and confirm your subscription.",
        );
    mail.assert_queued_where::<ConfirmSubscription>(|queued| queued.has_to("gus@example.com"));

    app.post("/mailing-list/blog/subscribe")
        .json(json!({ "email": "hal@example.com" }))
        .await
        .assert_ok()
        .assert_json_path("status", "pending");

    app.post("/mailing-list/blog/subscribe")
        .header("hx-request", "true")
        .form([("email", "ivy@example.com")])
        .await
        .assert_ok()
        .assert_see("check your inbox");

    app.post("/mailing-list/nope/subscribe")
        .json(json!({ "email": "jo@example.com" }))
        .await
        .assert_status(404);

    app.scope(async || {
        let gus = Subscriber::first_where(Subscriber::email.eq("gus@example.com"))
            .await?
            .expect("the row");
        assert_eq!(gus.name.as_deref(), Some("Gus"));
        assert_eq!(gus.consent_source.as_deref(), Some("footer"));
        assert_eq!(gus.consent_ip.as_deref(), Some("127.0.0.1"));
        Ok::<_, laravel::Error>(())
    })
    .await?;

    // Five a minute per IP address by default; the requests above count too.
    let mut last = 0;
    for _ in 0..3 {
        last = app
            .post("/mailing-list/blog/subscribe")
            .json(json!({ "email": "kim@example.com" }))
            .await
            .status()
            .as_u16();
    }
    assert_eq!(last, 429);
    Ok(())
}

async fn the_prefix_and_the_subscribe_route_are_settings(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(
        connection,
        &[
            ("MAILING_LIST_PREFIX", "newsletter"),
            ("MAILING_LIST_SUBSCRIBE_ROUTE", "false"),
        ],
    )
    .await;
    let mail = app.scope(async || mail::fake()).await;
    app.post("/newsletter/blog/subscribe")
        .json(json!({ "email": "lee@example.com" }))
        .await
        .assert_status(404);
    let link = app
        .scope(async || {
            lists::get("blog")
                .await?
                .subscribe(Subscription::new("lee@example.com"))
                .await?;
            Ok::<_, laravel::Error>(confirm_link(&mail, "lee@example.com"))
        })
        .await?;
    assert!(link.contains("/newsletter/confirm/"), "{link}");
    app.get(&link).await.assert_ok();
    Ok(())
}

on_each_database! {
    subscribe_confirm_and_leave => "mailing_flow",
    links_must_be_signed_and_fresh => "mailing_links",
    repeated_requests_dont_spam => "mailing_repeat",
    lists_are_separate => "mailing_lists",
    suppressed_addresses_get_nothing => "mailing_suppressed",
    forget_erases_the_consent_record => "mailing_forget",
    a_wrong_address_is_an_error_under_the_field => "mailing_address",
    the_subscribe_route => "mailing_route",
    the_prefix_and_the_subscribe_route_are_settings => "mailing_prefix",
}
