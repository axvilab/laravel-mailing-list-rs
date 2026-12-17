mod support;

use laravel::config::database::ConnectionConfig;
use laravel::event;
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel_mailing_list::events::CampaignFinished;
use laravel_mailing_list::models::{
    Campaign, CampaignStatus, Delivery, DeliveryStatus, Status, Subscriber, Suppression, SuppressionReason,
};
use laravel_mailing_list::{CampaignMail, SendDeliveries, Stats, lists};

use crate::support::on_each_database;

async fn subscriber(list: &str, email: &str, name: Option<&str>, status: Status) -> laravel::Result<Subscriber> {
    create!(Subscriber {
        list,
        email,
        name: name.map(str::to_owned),
        status,
        requested_at: laravel::now(),
    })
    .await
}

async fn a_preview_sends_nothing(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let mail = app.scope(async || mail::fake()).await;

    app.scope(async || {
        let campaign = lists::get("blog")
            .await?
            .campaign("December news")
            .markdown("# Hi {{ subscriber.name }}")
            .create()
            .await?;
        let preview = campaign.preview("Ann", "ann@example.com").await?;
        assert_eq!(preview.subject, "December news");
        assert_eq!(preview.list, "AxVi blog");
        assert!(preview.html.contains("<h1>Hi Ann</h1>"), "{}", preview.html);
        assert!(!preview.unsubscribe_url.contains("unsubscribe"));
        assert_eq!(Campaign::find_or_fail(campaign.id).await?.status, CampaignStatus::Draft);
        assert_eq!(Delivery::query().count().await?, 0);
        Ok::<_, laravel::Error>(())
    })
    .await?;
    mail.assert_nothing_sent();
    Ok(())
}

async fn goes_to_confirmed_subscribers_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let (mail, events) = app.scope(async || (mail::fake(), event::fake())).await;

    let campaign = app
        .scope(async || {
            subscriber("blog", "ann@example.com", Some("Ann"), Status::Subscribed).await?;
            subscriber("blog", "bob@example.com", None, Status::Subscribed).await?;
            subscriber("blog", "cat@example.com", None, Status::Pending).await?;
            subscriber("blog", "dan@example.com", None, Status::Unsubscribed).await?;
            subscriber("blog", "eve@example.com", None, Status::Subscribed).await?;
            subscriber("news", "fay@example.com", None, Status::Subscribed).await?;
            create!(Suppression {
                email: "eve@example.com",
                reason: SuppressionReason::Bounce,
            })
            .await?;

            let campaign = lists::get("blog")
                .await?
                .campaign("December news")
                .markdown(
                    "# Hi {% if subscriber.name %}{{ subscriber.name }}{% else %}there{% endif %}\n\nNew posts are up.",
                )
                .create()
                .await?;
            assert_eq!(campaign.status, CampaignStatus::Draft);
            campaign.send().await?;
            assert!(campaign.send().await.is_err(), "a campaign goes out once");
            Ok::<_, laravel::Error>(campaign)
        })
        .await?;

    let sent = mail.sent::<CampaignMail>();
    assert_eq!(
        sent.len(),
        2,
        "only the confirmed, unsuppressed subscribers of the list"
    );
    let ann = sent.iter().find(|m| m.has_to("ann@example.com")).expect("Ann's copy");
    assert_eq!(ann.subject(), "December news");
    let html = ann.html().expect("HTML");
    assert!(html.contains("<h1>Hi Ann</h1>"), "{html}");
    assert!(html.contains("subscribed to AxVi blog"), "{html}");
    assert!(ann.text().is_some_and(|text| text.contains("New posts are up.")));
    let bob = sent.iter().find(|m| m.has_to("bob@example.com")).expect("Bob's copy");
    assert!(bob.html().is_some_and(|html| html.contains("<h1>Hi there</h1>")));

    // The one-click headers Gmail and Yahoo ask for, with a link that works.
    let mailable = ann.mailable().clone();
    let email = app.scope(async || mail::render(mailable)).await?;
    let header = |name: &str| {
        email
            .headers()
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
    };
    assert_eq!(
        header("List-Unsubscribe-Post").as_deref(),
        Some("List-Unsubscribe=One-Click")
    );
    let link = header("List-Unsubscribe").expect("List-Unsubscribe");
    assert_eq!(link, format!("<{}>", ann.mailable().unsubscribe_url));
    app.post(&ann.mailable().unsubscribe_url)
        .header("sec-fetch-site", "cross-site")
        .await
        .assert_ok();

    app.scope(async || {
        let campaign = Campaign::find_or_fail(campaign.id).await?;
        assert_eq!(campaign.status, CampaignStatus::Sent);
        assert!(campaign.finished_at.is_some());
        assert_eq!(
            campaign.stats().await?,
            Stats {
                sent: 2,
                skipped: 1,
                ..Stats::default()
            }
        );
        assert_eq!(
            lists::get("blog").await?.status("ann@example.com").await?,
            Some(Status::Unsubscribed)
        );
        Ok::<_, laravel::Error>(())
    })
    .await?;
    events.assert_dispatched_times::<CampaignFinished>(1);
    events.assert_dispatched_where::<CampaignFinished>(|e| e.sent == 2 && e.skipped == 1 && e.failed == 0);
    Ok(())
}

async fn running_jobs_again_sends_nothing_twice(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let mail = app.scope(async || mail::fake()).await;
    let (campaign, ids) = app
        .scope(async || {
            let ann = subscriber("blog", "ann@example.com", None, Status::Subscribed).await?;
            let bob = subscriber("blog", "bob@example.com", None, Status::Subscribed).await?;
            let campaign = lists::get("blog")
                .await?
                .campaign("Hello")
                .html("<p>Hello {{ subscriber.email }}</p>")
                .create()
                .await?;
            campaign.send().await?;
            Ok::<_, laravel::Error>((campaign, vec![ann.id, bob.id]))
        })
        .await?;
    assert_eq!(mail.sent::<CampaignMail>().len(), 2);

    // A worker that crashed and runs its job again, and a duplicate job: nothing is mailed again.
    app.scope(async || {
        update!(Campaign::query().filter(Campaign::id.eq(campaign.id)) {
            status: CampaignStatus::Sending,
        })
        .await
    })
    .await?;
    app.job(SendDeliveries {
        campaign_id: campaign.id,
        subscriber_ids: ids.clone(),
    })
    .await
    .assert_succeeded();
    assert_eq!(mail.sent::<CampaignMail>().len(), 2);
    Ok(())
}

async fn unknown_and_failed_deliveries_wait_for_a_decision(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let mail = app.scope(async || mail::fake()).await;
    let campaign = app
        .scope(async || {
            subscriber("blog", "ann@example.com", None, Status::Subscribed).await?;
            subscriber("blog", "bob@example.com", None, Status::Subscribed).await?;
            subscriber("blog", "cat@example.com", None, Status::Subscribed).await?;
            let campaign = lists::get("blog")
                .await?
                .campaign("Hello")
                .markdown("Hello")
                .create()
                .await?;
            // A crash left Ann's copy claimed, and the mailer refused Bob's.
            let ann = Subscriber::first_where(Subscriber::email.eq("ann@example.com"))
                .await?
                .expect("Ann");
            let bob = Subscriber::first_where(Subscriber::email.eq("bob@example.com"))
                .await?
                .expect("Bob");
            create!(Delivery {
                campaign_id: campaign.id,
                subscriber_id: ann.id,
                status: DeliveryStatus::Sending,
            })
            .await?;
            create!(Delivery {
                campaign_id: campaign.id,
                subscriber_id: bob.id,
                status: DeliveryStatus::Failed,
                error: "550 mailbox full",
            })
            .await?;
            campaign.send().await?;
            Ok::<_, laravel::Error>(campaign)
        })
        .await?;

    let sent = mail.sent::<CampaignMail>();
    assert_eq!(sent.len(), 1, "only Cat's copy goes out by itself");
    assert!(sent[0].has_to("cat@example.com"));

    app.scope(async || {
        let campaign = Campaign::find_or_fail(campaign.id).await?;
        assert_eq!(
            campaign.status,
            CampaignStatus::Sending,
            "an unknown delivery keeps it open"
        );
        let stats = campaign.stats().await?;
        assert_eq!((stats.sending, stats.failed, stats.sent), (1, 1, 1));

        assert_eq!(campaign.retry_failed().await?, 1);
        assert_eq!(campaign.resend_unknown().await?, 1);
        let campaign = Campaign::find_or_fail(campaign.id).await?;
        assert_eq!(campaign.status, CampaignStatus::Sent);
        assert_eq!(campaign.stats().await?.sent, 3);
        Ok::<_, laravel::Error>(())
    })
    .await?;
    assert_eq!(mail.sent::<CampaignMail>().len(), 3);
    Ok(())
}

async fn cancelling_and_mistakes(connection: ConnectionConfig) -> laravel::Result<()> {
    let app = support::app(connection, &[]).await;
    let mail = app.scope(async || mail::fake()).await;
    app.scope(async || {
        subscriber("blog", "ann@example.com", None, Status::Subscribed).await?;
        let blog = lists::get("blog").await?;

        let error = blog
            .campaign("Broken")
            .markdown("Hello\n{% if %}")
            .create()
            .await
            .expect_err("an error")
            .to_string();
        assert!(error.contains("line 2"), "{error}");
        assert!(blog.campaign("").markdown("Hi").create().await.is_err());
        assert!(blog.campaign("Empty").create().await.is_err());

        let campaign = blog.campaign("Later").markdown("Hi").create().await?;
        campaign.cancel().await?;
        assert!(campaign.send().await.is_err());
        let campaign = Campaign::find_or_fail(campaign.id).await?;
        assert_eq!(campaign.status, CampaignStatus::Cancelled);

        let with_text = blog
            .campaign("With text")
            .markdown("**Hi**")
            .text("Hi {{ subscriber.email }}")
            .create()
            .await?;
        with_text.send().await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let sent = mail.sent::<CampaignMail>();
    assert_eq!(sent.len(), 1);
    let text = sent[0].text().expect("text");
    assert!(text.starts_with("Hi ann@example.com"), "{text}");
    assert!(text.contains("Unsubscribe from AxVi blog: http"), "{text}");
    Ok(())
}

on_each_database! {
    a_preview_sends_nothing => "mailing_preview",
    goes_to_confirmed_subscribers_once => "mailing_campaign",
    running_jobs_again_sends_nothing_twice => "mailing_rerun",
    unknown_and_failed_deliveries_wait_for_a_decision => "mailing_unknown",
    cancelling_and_mistakes => "mailing_cancel",
}
