mod support;

use laravel::config::database::ConnectionConfig;
use laravel::mail;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_mailing_list::models::{Status, Subscriber, Suppression, SuppressionReason};
use laravel_mailing_list::{CampaignMail, ConfirmSubscription, lists};

use crate::support::on_each_database;

/// Writes `contents` to a file of its own in the temp folder and returns its path.
fn csv_file(name: &str, contents: &str) -> String {
    let path = std::env::temp_dir().join(format!("mailing-list-{}-{name}.csv", std::process::id()));
    std::fs::write(&path, contents).expect("a temp file");
    path.display().to_string()
}

async fn importing_and_exporting(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let mail = app.scope(async || mail::fake()).await;
    app.scope(async || {
        create!(Suppression {
            email: "eve@example.com",
            reason: SuppressionReason::Complaint,
        })
        .await?;
        create!(Subscriber {
            list: "blog",
            email: "old@example.com",
            status: Status::Subscribed,
            requested_at: laravel::now(),
        })
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;

    let file = csv_file(
        "import",
        "Email,Name,Locale\nAnn@Example.com,Ann,en\nnot-an-email,X,\neve@example.com,Eve,\nold@example.com,,\nbob@example.com,,uk\n",
    );
    app.command(&format!("mailing-list:import blog {file}"))
        .await
        .assert_failed()
        .assert_error_output_contains("--subscribed");
    app.command(&format!("mailing-list:import blog {file} --subscribed"))
        .await
        .assert_successful()
        .assert_error_output_contains("Line 3: `not-an-email`")
        .assert_error_output_contains("Added 2, already subscribed 1, suppressed 1, invalid 1.");
    mail.assert_nothing_sent();

    app.scope(async || {
        let ann = Subscriber::first_where(Subscriber::email.eq("ann@example.com"))
            .await?
            .expect("Ann");
        assert_eq!(ann.status, Status::Subscribed);
        assert_eq!(ann.name.as_deref(), Some("Ann"));
        assert_eq!(ann.consent_source.as_deref(), Some("import"));
        assert!(ann.confirmed_at.is_some());
        assert_eq!(lists::get("blog").await?.status("eve@example.com").await?, None);
        Ok::<_, laravel::Error>(())
    })
    .await?;

    let file = csv_file("confirm", "email\ncat@example.com\nann@example.com\n");
    app.command(&format!("mailing-list:import news {file} --send-confirmation"))
        .await
        .assert_successful()
        .assert_error_output_contains("Added 2");
    mail.assert_queued_times::<ConfirmSubscription>(2);
    app.scope(async || {
        assert_eq!(
            lists::get("news").await?.status("cat@example.com").await?,
            Some(Status::Pending)
        );
        Ok::<_, laravel::Error>(())
    })
    .await?;

    app.command("mailing-list:export blog")
        .await
        .assert_successful()
        .assert_output_contains("email,name,locale,status,consent_source,confirmed_at")
        .assert_output_contains("ann@example.com,Ann,en,subscribed,import,")
        .assert_output_contains("bob@example.com,,uk,subscribed,import,")
        .assert_output_missing("cat@example.com")
        .assert_error_output_contains("3 subscribers.");

    let no_email = csv_file("bad", "name\nAnn\n");
    app.command(&format!("mailing-list:import blog {no_email} --subscribed"))
        .await
        .assert_failed();
    Ok(())
}

async fn campaigns_from_the_console(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let mail = app.scope(async || mail::fake()).await;
    let id = app
        .scope(async || {
            create!(Subscriber {
                list: "blog",
                email: "ann@example.com",
                status: Status::Subscribed,
                requested_at: laravel::now(),
            })
            .await?;
            let campaign = lists::get("blog")
                .await?
                .campaign("Hello")
                .markdown("Hi")
                .create()
                .await?;
            Ok::<_, laravel::Error>(campaign.id)
        })
        .await?;
    app.command(&format!("mailing-list:send {id}"))
        .await
        .assert_successful();
    app.command(&format!("mailing-list:send {id}")).await.assert_failed();
    assert_eq!(mail.sent::<CampaignMail>().len(), 1);
    app.command(&format!("mailing-list:status {id}"))
        .await
        .assert_successful()
        .assert_output_contains("sent");
    app.command(&format!("mailing-list:retry-failed {id}"))
        .await
        .assert_successful()
        .assert_error_output_contains("Queued 0");
    app.command(&format!("mailing-list:resend-unknown {id}"))
        .await
        .assert_successful()
        .assert_error_output_contains("Queued 0");
    Ok(())
}

async fn suppressing_and_pruning(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let _mail = app.scope(async || mail::fake()).await;
    app.command("mailing-list:suppress Eve@Example.com --note=asked")
        .await
        .assert_successful();
    app.command("mailing-list:suppress eve@example.com")
        .await
        .assert_successful();
    app.command("mailing-list:suppress nope").await.assert_failed();
    app.scope(async || {
        assert_eq!(Suppression::query().count().await?, 1);
        create!(Subscriber {
            list: "blog",
            email: "old@example.com",
            status: Status::Pending,
            requested_at: laravel::now(),
        })
        .await?;
        create!(Subscriber {
            list: "blog",
            email: "kept@example.com",
            status: Status::Subscribed,
            requested_at: laravel::now(),
        })
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;

    app.travel(31.days());
    app.scope(async || {
        create!(Subscriber {
            list: "blog",
            email: "new@example.com",
            status: Status::Pending,
            requested_at: laravel::now(),
        })
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    app.command("mailing-list:prune")
        .await
        .assert_successful()
        .assert_error_output_contains("Deleted 1");
    app.scope(async || {
        let blog = lists::get("blog").await?;
        assert_eq!(blog.status("old@example.com").await?, None);
        assert_eq!(blog.status("new@example.com").await?, Some(Status::Pending));
        assert_eq!(blog.status("kept@example.com").await?, Some(Status::Subscribed));
        Ok::<_, laravel::Error>(())
    })
    .await
}

on_each_database! {
    importing_and_exporting => "mailing_import",
    campaigns_from_the_console => "mailing_console",
    suppressing_and_pruning => "mailing_prune",
}
