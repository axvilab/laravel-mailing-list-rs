//! The Rust code of the README and of the pages in `docs/` is code of this file, so a page can't
//! show what doesn't compile. `// …` on a page stands for what it leaves out.
#![cfg(all(feature = "mailchimp", feature = "template-engine"))]
#![allow(dead_code, clippy::missing_errors_doc, clippy::similar_names)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use laravel::config::database::ConnectionConfig;
use laravel::event::{Event, listener};
use laravel::foundation::ApplicationBuilder;
use laravel::http::Request;
use laravel::mail;
use laravel::model::create;
use laravel::schedule::{self, Schedule};
use laravel::testing::prelude::*;
use laravel_mailing_list::events::Confirmed;
use laravel_mailing_list::lists::ListHandle;
use laravel_mailing_list::models::{Suppression, SuppressionReason};
use laravel_mailing_list::{List, MailingListServiceProvider, Subscribed, Subscription, lists};

fn install() -> ApplicationBuilder {
    Application::configure().with_providers(|providers| {
        providers.add(
            MailingListServiceProvider::new()
                .list("blog", List::local().name("AxVi blog"))
                .list("product", List::local().name("Product news")),
        );
    })
}

fn mailchimp() -> MailingListServiceProvider {
    MailingListServiceProvider::new()
        .list("blog", List::local())
        .list("product", List::mailchimp("a1b2c3d4e5").name("Product news"))
}

fn template_engine() -> ApplicationBuilder {
    Application::configure().with_providers(|providers| {
        providers.add(laravel_template_engine::TemplateEngineServiceProvider::new());
        providers.add(
            MailingListServiceProvider::new()
                .with_template_engine()
                .list("blog", List::local().name("AxVi blog")),
        );
    })
}

async fn from_a_template(blog: ListHandle, template_id: i64) -> laravel::Result<()> {
    blog.campaign("December issue")
        .template(template_id)
        .create()
        .await?
        .send()
        .await?;
    Ok(())
}

mod console {
    use super::*;

    #[schedule::tasks]
    fn schedule(schedule: &mut Schedule) {
        schedule.command("mailing-list:prune").daily();
    }
}

#[listener]
pub async fn count_the_confirmed(event: Event<Confirmed>) -> laravel::Result<()> {
    let list = &event.list;
    drop(list.clone());
    Ok(())
}

struct SubscribeForm {
    email: String,
    name: String,
}

async fn a_form_of_your_own(blog: ListHandle, form: SubscribeForm, request: Request) -> laravel::Result<Subscribed> {
    let outcome = blog
        .subscribe(
            Subscription::new(&form.email)
                .name(&form.name)
                .locale("en")
                .source("pricing-page")
                .ip(request.ip().to_string()),
        )
        .await?;
    Ok(outcome)
}

#[tokio::test]
async fn a_list_from_code() -> laravel::Result<()> {
    let mut connection = ConnectionConfig::new("sqlite::memory:");
    connection.max_connections = 1;
    let app = install()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .create();
    app.command("migrate").await.assert_successful();
    app.scope(async || {
        let blog = lists::get("blog").await?;
        blog.subscribe(Subscription::new("Ann@Example.com").name("Ann")).await?;

        let status = blog.status("ann@example.com").await?;
        let subscribed = blog.is_subscribed("ann@example.com").await?;
        assert!(status.is_some() && !subscribed);

        let campaign = blog
            .campaign("New on the blog")
            .markdown("# Hi {{ subscriber.name }}\n\nThere is a new post.")
            .create()
            .await?;

        campaign.send().await?;
        assert!(campaign.send().await.is_err(), "a campaign is sent once");

        let campaign = blog
            .campaign("New on the blog: four packages")
            .markdown(
                "# Hi {% if subscriber.name %}{{ subscriber.name }}{% else %}there{% endif %}\n\n\
                 I wrote about [four packages for Laravel Rust](https://axvi.dev/blog/four-packages-for-laravel-rust).",
            )
            .create()
            .await?;
        let preview = campaign.preview("Ann", "ann@example.com").await?;
        let page = mail::render(preview.clone())?;
        mail::to("me@example.com").send(preview).await?;
        assert!(page.html().is_some_and(|html| html.contains("Hi Ann")));

        let stats = campaign.stats().await?;
        campaign.cancel().await?;
        assert_eq!(stats.sent, 0);

        blog.unsubscribe("ann@example.com").await?;
        blog.forget("ann@example.com").await?;
        create!(Suppression {
            email: "ann@example.com",
            reason: SuppressionReason::Bounce
        })
        .await?;
        Ok(())
    })
    .await
}

#[test]
fn every_setting_is_on_its_page() {
    let names = |text: &str| -> BTreeSet<String> {
        text.split(|letter: char| !(letter.is_ascii_uppercase() || letter == '_'))
            .filter(|word| word.starts_with("MAILING_LIST_") || word.starts_with("MAILCHIMP_"))
            .map(str::to_owned)
            .collect()
    };
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/reference/settings.md");

    assert_eq!(names(&read(&page)), names(include_str!("../src/config.rs")));
}

#[test]
fn the_code_of_the_pages_is_here() {
    let here = squeeze(include_str!("docs.rs"));
    let readme = Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md");
    let missing: Vec<_> = pages()
        .iter()
        .chain([&readme])
        .flat_map(|page| blocks(page, "rust").into_iter().map(move |block| (page, block)))
        .filter(|(_, block)| {
            let mut statements = block.split("// …").flat_map(|piece| piece.split(";\n"));
            statements.any(|statement| !here.contains(&squeeze(statement)))
        })
        .map(|(page, block)| format!("{}:\n{block}", page.display()))
        .collect();

    assert!(
        missing.is_empty(),
        "code that isn't in tests/docs.rs:\n\n{}",
        missing.join("\n\n")
    );
}

#[test]
fn links_lead_to_pages() {
    for page in pages() {
        let text = read(&page);
        for link in text
            .split("](")
            .skip(1)
            .filter_map(|rest| rest.split_once(')'))
            .map(|(link, _)| link)
        {
            let file = link.split('#').next().unwrap_or_default();
            if file.is_empty() || link.starts_with("http") {
                continue;
            }
            let target = page.with_file_name(file);
            assert!(target.exists(), "{} links to {link}", page.display());
        }
    }
}

fn pages() -> Vec<PathBuf> {
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("docs")];
    let mut pages = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).expect("a folder of docs") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "md") {
                pages.push(path);
            }
        }
    }
    pages
}

fn read(page: &Path) -> String {
    fs::read_to_string(page).expect("a page")
}

fn blocks(page: &Path, language: &str) -> Vec<String> {
    read(page)
        .split(&format!("```{language}\n"))
        .skip(1)
        .filter_map(|rest| rest.split_once("```"))
        .map(|(block, _)| block.to_owned())
        .collect()
}

/// A page may break lines where this file doesn't, and rustfmt adds commas at their ends.
fn squeeze(code: &str) -> String {
    let code: String = code.split_whitespace().collect();
    code.replace(",)", ")")
}
