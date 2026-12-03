#![cfg(feature = "template-engine")]

mod support;

use laravel::mail::{self, Message};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_mailing_list::models::{Campaign, CampaignStatus, Status, Subscriber};
use laravel_mailing_list::{ConfirmSubscription, Subscription, lists};
use laravel_template_engine::{Settings, TemplateInput, templates};

fn mail_template(type_key: &str, name: &str, active: bool, texts: &[(&str, &str, &str)]) -> TemplateInput {
    let mut input = TemplateInput::mail(type_key, name);
    for (locale, subject, body) in texts {
        input = input.content(*locale, *subject, *body);
    }
    input.is_active = active;
    if let Settings::Mail(mail) = &mut input.settings {
        mail.to = vec!["subscriber".into()];
    }
    input
}

/// The `href` of the first link in `html`.
fn first_link(html: &str) -> String {
    let start = html.find("href=\"").expect("a link") + 6;
    let end = start + html[start..].find('"').expect("the link's end");
    html[start..end].replace("&amp;", "&")
}

#[tokio::test]
async fn the_confirmation_comes_from_a_template_in_the_subscribers_language() -> laravel::Result<()> {
    let app = support::template_engine_app().await;
    let mail = app.scope(async || mail::fake()).await;

    // Without a template, the package's own email goes out.
    app.scope(async || {
        lists::get("blog")
            .await?
            .subscribe(Subscription::new("ann@example.com"))
            .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    mail.assert_queued::<ConfirmSubscription>();

    app.command("template-engine:install-defaults")
        .await
        .assert_successful();
    app.scope(async || {
        let defaults = laravel_template_engine::Template::query()
            .filter(laravel_template_engine::Template::type_key.eq("mailing-list.confirm"))
            .get()
            .await?;
        assert_eq!(defaults.len(), 1, "install-defaults creates the confirmation template");
        defaults.into_iter().next().expect("one").delete().await?;

        templates::create(mail_template(
            "mailing-list.confirm",
            "Confirmation",
            true,
            &[
                ("en", "Confirm {{ list }}", "<a href=\"{{ url }}\">Confirm</a>"),
                (
                    "uk",
                    "Підтвердіть {{ list }}",
                    "<p>Привіт, {{ subscriber.name }}!</p><a href=\"{{ url }}\">Підтвердити</a>",
                ),
            ],
        ))
        .await?;
        lists::get("blog")
            .await?
            .subscribe(Subscription::new("olena@example.com").name("Олена").locale("uk"))
            .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;

    mail.assert_queued_times::<ConfirmSubscription>(1);
    let sent = mail.sent::<Message>();
    let olena = sent
        .iter()
        .find(|m| m.has_to("olena@example.com"))
        .expect("Olena's email");
    assert_eq!(olena.subject(), "Підтвердіть AxVi blog");
    let html = olena.html().expect("HTML");
    assert!(html.contains("Привіт, Олена!"), "{html}");

    app.get(first_link(html))
        .await
        .assert_ok()
        .assert_see("You're subscribed");
    app.scope(async || {
        assert_eq!(
            lists::get("blog").await?.status("olena@example.com").await?,
            Some(Status::Subscribed)
        );
        Ok::<_, laravel::Error>(())
    })
    .await
}

#[tokio::test]
async fn a_campaign_from_a_template_with_one_click_unsubscribe() -> laravel::Result<()> {
    let app = support::template_engine_app().await;
    let mail = app.scope(async || mail::fake()).await;

    let campaign = app
        .scope(async || {
            for (email, locale) in [("ann@example.com", "en"), ("olena@example.com", "uk")] {
                create!(Subscriber {
                    list: "blog",
                    email,
                    locale: locale.to_owned(),
                    status: Status::Subscribed,
                    requested_at: laravel::now(),
                })
                .await?;
            }
            let issue = templates::create(mail_template(
                "mailing-list.campaign",
                "December issue",
                false,
                &[
                    (
                        "en",
                        "December on {{ list }}",
                        "<p>News</p><a href=\"{{ unsubscribe_url }}\">Unsubscribe</a>",
                    ),
                    (
                        "uk",
                        "Грудень у {{ list }}",
                        "<p>Новини</p><a href=\"{{ unsubscribe_url }}\">Відписатися</a>",
                    ),
                ],
            ))
            .await?;

            let blog = lists::get("blog").await?;
            let other = templates::create(mail_template(
                "mailing-list.confirm",
                "Not a campaign",
                false,
                &[("en", "x", "{{ url }}")],
            ))
            .await?;
            assert!(blog.campaign("Wrong").template(other.id).create().await.is_err());
            assert!(blog.campaign("Gone").template(9999).create().await.is_err());

            let campaign = blog.campaign("December").template(issue.id).create().await?;
            campaign.send().await?;
            Ok::<_, laravel::Error>(campaign)
        })
        .await?;

    let sent = mail.sent::<Message>();
    assert_eq!(sent.len(), 2);
    let olena = sent
        .iter()
        .find(|m| m.has_to("olena@example.com"))
        .expect("Olena's copy");
    assert_eq!(olena.subject(), "Грудень у AxVi blog");
    let ann = sent.iter().find(|m| m.has_to("ann@example.com")).expect("Ann's copy");
    assert_eq!(ann.subject(), "December on AxVi blog");

    let header = |name: &str| {
        ann.headers()
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    assert_eq!(
        header("List-Unsubscribe-Post").as_deref(),
        Some("List-Unsubscribe=One-Click")
    );
    let link = first_link(ann.html().expect("HTML"));
    assert_eq!(header("List-Unsubscribe"), Some(format!("<{link}>")));
    app.post(&link).header("sec-fetch-site", "cross-site").await.assert_ok();

    app.scope(async || {
        let campaign = Campaign::find_or_fail(campaign.id).await?;
        assert_eq!(campaign.status, CampaignStatus::Sent);
        assert_eq!(campaign.stats().await?.sent, 2);
        assert_eq!(
            lists::get("blog").await?.status("ann@example.com").await?,
            Some(Status::Unsubscribed)
        );
        Ok::<_, laravel::Error>(())
    })
    .await
}
