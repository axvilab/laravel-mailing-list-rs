//! The package's own texts go through the framework's translations; the English ones are its keys.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::mail::{self, MailFake};
use laravel::testing::prelude::*;
use laravel_mailing_list::models::Subscriber;
use laravel_mailing_list::{ConfirmSubscription, Subscription, lists};

use crate::support::on_each_database;

/// Subscribes `ann@example.com` and gives the subject and the body of the email that asks to confirm.
async fn confirmation(app: &Application, subscription: Subscription) -> laravel::Result<(String, String)> {
    let mail: MailFake = app.scope(async || mail::fake()).await;
    app.scope(async || lists::get("blog").await?.subscribe(subscription).await)
        .await?;

    let queued = mail.queued::<ConfirmSubscription>();
    let email = queued.first().expect("a confirmation email");
    Ok((
        email.subject().to_owned(),
        email.html().expect("an HTML body").to_owned(),
    ))
}

async fn english_reads_as_it_always_did(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;

    let (subject, html) = confirmation(&app, Subscription::new("ann@example.com").name("Ann <b>")).await?;
    assert_eq!(subject, "Confirm your subscription to AxVi blog");
    for text in [
        "<h1>Hi Ann &lt;b&gt;, please confirm your subscription</h1>",
        "<p>You asked to get AxVi blog. Confirm it's you, and you're in:</p>",
        "Confirm subscription",
        "<p>The link works for 7 days. If you didn't ask for this, ignore this email and you won't hear from us.</p>",
    ] {
        assert!(html.contains(text), "{text}\n\n{html}");
    }

    let link = app
        .scope(async || laravel::url::signed_route(laravel_mailing_list::unsubscribe, 1_i64))
        .await?;
    app.get(&link)
        .await
        .assert_see_html("<html lang=\"en\">")
        .assert_see_html("<h1>Unsubscribe from AxVi blog?</h1>")
        .assert_see_html("<p>ann@example.com will stop getting these emails.</p>")
        .assert_see_html("<button type=\"submit\">Unsubscribe</button>");
    app.post(&link)
        .await
        .assert_see_html("<h1>You're unsubscribed</h1>")
        .assert_see_html("<p>ann@example.com no longer gets AxVi blog. Sorry to see you go.</p>");
    app.get("/mailing-list/confirm/1").await.assert_see_html(
        "<h1>This link has expired</h1>\n<p>Confirmation links work for a limited time. Subscribe again and we'll send you a fresh one.</p>",
    );
    Ok(())
}

async fn the_applications_language_translates_pages_and_mails(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[("APP_LOCALE", "es")]).await;

    let (subject, html) = confirmation(&app, Subscription::new("ann@example.com").name("Ann")).await?;
    assert_eq!(subject, "Confirma tu suscripción a AxVi blog");
    for text in [
        "Hola, Ann: confirma tu suscripción",
        "Pediste recibir AxVi blog.",
        "El enlace funciona 7 días.",
    ] {
        assert!(html.contains(text), "{text}\n\n{html}");
    }

    let link = app
        .scope(async || laravel::url::signed_route(laravel_mailing_list::unsubscribe, 1_i64))
        .await?;
    app.get(&link)
        .await
        .assert_see_html("<html lang=\"es\">")
        .assert_see_html("<h1>¿Darse de baja de AxVi blog?</h1>")
        .assert_see_html("<p>ann@example.com will stop getting these emails.</p>");
    app.post("/mailing-list/news/subscribe")
        .header("hx-request", "true")
        .form([("email", "bob@example.com")])
        .await
        .assert_see("Casi listo: revisa tu correo.");
    Ok(())
}

async fn a_subscriber_gets_the_mail_in_their_own_language(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;

    let (subject, html) = confirmation(&app, Subscription::new("ann@example.com").locale("es")).await?;
    assert_eq!(subject, "Confirma tu suscripción a AxVi blog");
    assert!(html.contains("Pediste recibir AxVi blog."), "{html}");
    app.scope(async || {
        assert_eq!(Subscriber::query().count().await?, 1);
        assert_eq!(laravel::lang::locale(), "en", "the visitor's page stays in theirs");
        Ok::<_, laravel::Error>(())
    })
    .await
}

on_each_database! {
    english_reads_as_it_always_did => "mailing_translations_english",
    the_applications_language_translates_pages_and_mails => "mailing_translations_spanish",
    a_subscriber_gets_the_mail_in_their_own_language => "mailing_translations_subscriber",
}
