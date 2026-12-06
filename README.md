# laravel-mailing-list

[![Crates.io](https://img.shields.io/crates/v/laravel-mailing-list.svg)](https://crates.io/crates/laravel-mailing-list)
[![Docs.rs](https://docs.rs/laravel-mailing-list/badge.svg)](https://docs.rs/laravel-mailing-list)
[![CI](https://github.com/axvilab/laravel-mailing-list-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/axvilab/laravel-mailing-list-rs/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

Mailing lists for [Laravel Rust](https://crates.io/crates/laravel-rust), in your own
application: people subscribe and confirm, you send campaigns through your own mailer, and they
leave with one click. No service to pay per subscriber, and the addresses stay in your database.

If your list already lives in Mailchimp, declare it as a Mailchimp list: the same calls add, read
and remove members there.

- [Features](#features)
- [Installation](#installation)
- [Lists](#lists)
- [Subscribing](#subscribing)
- [Confirming and unsubscribing](#confirming-and-unsubscribing)
- [Campaigns](#campaigns)
- [When a send is interrupted](#when-a-send-is-interrupted)
- [Mailchimp](#mailchimp)
- [Texts from laravel-template-engine](#texts-from-laravel-template-engine)
- [The suppression list](#the-suppression-list)
- [Importing and exporting](#importing-and-exporting)
- [Commands](#commands)
- [Events](#events)
- [Changing the pages and emails](#changing-the-pages-and-emails)
- [Configuration](#configuration)
- [Testing](#testing)
- [License](#license)

## Features

- **Double opt-in.** A subscription starts pending, and the person confirms it from a link that
  expires. Asking again resends the email at most every 10 minutes, so a form can't be used to
  flood someone's inbox.
- **A consent record.** Each subscription keeps where it came from, the IP address, and when it
  was asked for and confirmed.
- **One-click unsubscribe.** Every campaign email carries `List-Unsubscribe` and
  `List-Unsubscribe-Post`, which Gmail and Yahoo require from bulk senders, and a link in the
  footer. The link opens a page with a button, so mail scanners that open links unsubscribe no
  one.
- **Campaigns in Markdown or HTML**, with the subscriber's name and their own unsubscribe link.
  Mistakes in the template show up when the campaign is created, with the line number.
- **Sent once.** A crash, a deploy or a job that runs twice never mails anyone a campaign twice.
- **A rate limit across workers**, 10 emails a second by default, so your SMTP server or provider
  isn't flooded.
- **A suppression list** of addresses that never get mail from any list again.
- **Mailchimp lists** behind the same calls (feature `mailchimp`).
- **Texts your team edits**, in several languages, with
  [laravel-template-engine](https://crates.io/crates/laravel-template-engine) (feature
  `template-engine`).
- **CSV import and export**, and commands for every step.
- Tested on SQLite, PostgreSQL and MySQL.

## Installation

```shell
cargo add laravel-mailing-list
```

Declare your lists in `src/app.rs`:

```rust
use laravel_mailing_list::{List, MailingListServiceProvider};

Application::configure()
    .with_providers(|providers| {
        providers.add(
            MailingListServiceProvider::new()
                .list("blog", List::local().name("AxVi blog"))
                .list("product", List::local().name("Product news")),
        );
    })
```

Then create the tables:

```shell
laravel migrate
```

Campaign emails go out from queued jobs, so run a queue worker. Schedule the cleanup of
subscriptions nobody confirmed, in `src/console/mod.rs`:

```rust
#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("mailing-list:prune").daily();
}
```

## Lists

A list's key, such as `blog`, goes into URLs and into the database, so keep it short and stable.
The name is what people see in emails and on the pages. One address on two lists is two separate
subscriptions.

```rust
use laravel_mailing_list::lists;

let blog = lists::get("blog").await?;
```

## Subscribing

The package registers a route for subscribe forms: `POST /mailing-list/{list}/subscribe`. It takes
`email`, and optionally `name` and `source`, allows 5 requests a minute from an IP address, and
answers each kind of form:

- an ordinary form gets a redirect back, with the message in the `mailing_list_status` flash;
- htmx gets a fragment, `<p class="mailing-list-pending" role="status">...</p>`;
- a client that wants JSON gets `{ "status": "pending", "message": "..." }`.

```html
<form method="post" action="/mailing-list/blog/subscribe">
    {{ csrf_field() }}
    <input type="hidden" name="source" value="footer">
    <input type="email" name="email" required>
    <button>Subscribe</button>
</form>
{% if session("mailing_list_status") %}<p>{{ session("mailing_list_status") }}</p>{% endif %}
```

To handle the form yourself, set `MAILING_LIST_SUBSCRIBE_ROUTE=false` and call the list:

```rust
use laravel_mailing_list::{Subscribed, Subscription, lists};

let outcome = lists::get("blog")
    .await?
    .subscribe(
        Subscription::new(&form.email)
            .name(&form.name)
            .locale("en")
            .source("pricing-page")
            .ip(request.ip().to_string()),
    )
    .await?;

match outcome {
    Subscribed::Pending => { /* "check your inbox" */ }
    Subscribed::AlreadySubscribed => { /* nothing was sent */ }
}
```

Addresses are trimmed and lowercased, so `Ann@Example.com` and `ann@example.com` are one person.
An address on the [suppression list](#the-suppression-list) gets the same answer as anyone else
and no email, so the form doesn't reveal the list.

Other calls on a list:

```rust
blog.status("ann@example.com").await?;        // Option<Status>: Pending, Subscribed, Unsubscribed
blog.is_subscribed("ann@example.com").await?; // subscribed and confirmed
blog.unsubscribe("ann@example.com").await?;
blog.forget("ann@example.com").await?;        // erases the subscription and its consent record
```

## Confirming and unsubscribing

The confirmation link is signed and works for 7 days (`MAILING_LIST_CONFIRM_EXPIRES_DAYS`). An
expired or altered link shows a page that asks the person to subscribe again. The signature is
checked before the subscriber is looked up, so guessing ids tells nothing.

The unsubscribe link in campaigns is signed and doesn't expire. `GET` shows a page with an
"Unsubscribe" button; `POST` unsubscribes. The `POST` route needs no session and no CSRF token,
because Gmail and Yahoo call it from their servers: the signature protects it.

Behind a load balancer that terminates TLS,
[trust the proxy](https://github.com/laravel/rust-framework/blob/main/docs/middleware.md#trusting-proxies),
or links signed for `https` fail their check.

## Campaigns

A campaign goes to every confirmed subscriber of a list. Its body is Markdown or HTML, and a
[MiniJinja](https://docs.rs/minijinja) template that sees:

| Variable | Value |
|---|---|
| `subscriber.name`, `subscriber.email` | The person it goes to |
| `list.name` | The list's name |
| `unsubscribe_url` | Their own unsubscribe link |

```rust
let campaign = lists::get("blog")
    .await?
    .campaign("New on the blog: four packages")
    .markdown(
        "# Hi {% if subscriber.name %}{{ subscriber.name }}{% else %}there{% endif %}\n\n\
         I wrote about [four packages for Laravel Rust](https://axvi.dev/blog/four-packages-for-laravel-rust).",
    )
    .create()
    .await?;

campaign.send().await?;
```

- `create` saves a draft, after rendering it once for a sample subscriber, so a mistake fails
  here and not halfway through the send.
- Values are escaped, so a subscriber named `<script>` stays text.
- `.text(..)` adds a plain-text part of your own; without it, the text part is generated from the
  HTML. Every email gets an unsubscribe footer either way.
- `send` works once; a campaign that is already going out says so. `cancel` stops it: copies no
  worker has picked up yet are skipped.
- `stats` counts the copies that are pending, in flight, sent, failed and skipped. When the last
  copy is done, the campaign becomes `Sent` and `CampaignFinished` is dispatched.

Someone who unsubscribes or is suppressed after the send started doesn't get their copy.

## When a send is interrupted

Each subscriber's copy is a row that a worker claims with a conditional update before it mails
it, and the rows have a unique key per campaign and subscriber. So running a job twice, two
workers, or a retry never mail anyone twice.

The one case the package can't decide for you is a worker that stops between handing the email
to the mailer and recording that it did. The email may or may not have left. Such copies stay
"unknown", the campaign stays open, and `mailing-list:status` shows them. When you know no worker
is still busy with them, `mailing-list:resend-unknown` mails them again, accepting that some
people may get the email twice. Copies the mailer refused are retried with
`mailing-list:retry-failed`.

## Mailchimp

With the `mailchimp` feature, a list can keep its members in a Mailchimp audience:

```toml
laravel-mailing-list = { version = "0.2", features = ["mailchimp"] }
```

```rust
MailingListServiceProvider::new()
    .list("blog", List::local())
    .list("product", List::mailchimp("a1b2c3d4e5").name("Product news"))
```

```ini
MAILCHIMP_API_KEY=0123456789abcdef-us21
```

The same calls, and the subscribe route, work on it:

- `subscribe` adds the member as `pending`, and Mailchimp sends its confirmation email. Someone
  who unsubscribed and comes back is asked to confirm again. A member who is already subscribed is
  left alone.
- `unsubscribe` sets the member to `unsubscribed`; `status` and `is_subscribed` read the member.
- `forget` deletes the member permanently, as a GDPR erasure asks. Mailchimp then refuses to add
  that address through the API again; the person has to use a Mailchimp signup form.
- Requests are retried on network errors, `429` and `5xx`, never on other `4xx`. Errors quote
  Mailchimp's own explanation, such as `Forgotten Email Not Subscribed`.

Campaigns, imports and exports of a Mailchimp list happen in Mailchimp.

## Texts from laravel-template-engine

With the `template-engine` feature, the people who run the business edit the texts in
[laravel-template-engine](https://crates.io/crates/laravel-template-engine), in every language,
without a deploy. Register both providers:

```toml
laravel-mailing-list = { version = "0.2", features = ["template-engine"] }
```

```rust
providers.add(laravel_template_engine::TemplateEngineServiceProvider::new());
providers.add(
    MailingListServiceProvider::new()
        .with_template_engine()
        .list("blog", List::local().name("AxVi blog")),
);
```

The package adds two template types:

- **`mailing-list.confirm`**, the confirmation email, with `subscriber`, `list`, `url` and
  `expires_days`. While an active template of this type exists, it replaces the built-in email, in
  the subscriber's language. `laravel template-engine:install-defaults` creates one to start from.
- **`mailing-list.campaign`**, campaigns written in the template editor, with `subscriber`,
  `list` and `unsubscribe_url`. Keep these templates inactive, and send one as a campaign:

  ```rust
  blog.campaign("December issue").template(template_id).create().await?.send().await?;
  ```

  Each subscriber gets it in their language, with the one-click unsubscribe headers.

## The suppression list

An address on the suppression list gets nothing from any list: not the confirmation email, not
campaigns, even if it was subscribed before. Add one with `mailing-list:suppress`, or create a
`Suppression` row, for example from your mail provider's bounce and complaint webhooks:

```rust
use laravel::model::create;
use laravel_mailing_list::models::{Suppression, SuppressionReason};

create!(Suppression { email: "ann@example.com", reason: SuppressionReason::Bounce }).await?;
```

## Importing and exporting

```shell
laravel mailing-list:import blog subscribers.csv --subscribed
laravel mailing-list:import blog subscribers.csv --send-confirmation
laravel mailing-list:export blog > blog.csv
```

The CSV needs an `email` column, and may have `name` and `locale`. Say how to treat the people you
import:

- `--subscribed` when you hold their consent already, such as an export of confirmed members from
  another service: they are subscribed at once and get no email.
- `--send-confirmation` to ask them: each new person gets the confirmation email.

Rows that aren't an email address are reported with their line numbers; suppressed addresses and
people already subscribed are left as they are. The same functions are in
`laravel_mailing_list::transfer`.

## Commands

| Command | Does |
|---|---|
| `mailing-list:import {list} {file} --subscribed\|--send-confirmation` | Imports a CSV |
| `mailing-list:export {list}` | Prints a list as CSV |
| `mailing-list:send {campaign}` | Starts sending a draft |
| `mailing-list:status {campaign}` | Shows where its copies stand |
| `mailing-list:resend-unknown {campaign}` | Mails the unknown copies again |
| `mailing-list:retry-failed {campaign}` | Tries the refused copies again |
| `mailing-list:suppress {email} [--note=..]` | Adds an address to the suppression list |
| `mailing-list:prune` | Deletes subscriptions nobody confirmed in time |

## Events

| Event | When |
|---|---|
| `SubscriptionRequested` | Someone asked to subscribe and was sent the confirmation |
| `Confirmed` | Someone confirmed |
| `Unsubscribed` | Someone left a list |
| `Forgotten` | A subscription was erased |
| `CampaignFinished` | Every copy of a campaign is done, with counts |

They are in `laravel_mailing_list::events`. Listen to them to keep a CRM in step, or to count
sign-ups.

## Changing the pages and emails

The pages and the confirmation and campaign emails are views. Override one by placing a file of
the same name in `resources/views/vendor/mailing-list/`:

| View | Shows |
|---|---|
| `layout.html` | The frame of the pages |
| `confirmed.html` | Subscription confirmed |
| `confirm-expired.html` | The confirmation link expired or was altered |
| `unsubscribe.html` | The "Unsubscribe?" button |
| `unsubscribed.html` | Unsubscribed |
| `subscribed.html` | The htmx fragment of the subscribe route |
| `mail/confirm.html` | The built-in confirmation email |
| `mail/campaign.html` | The frame and footer of campaign emails |

The routes' handlers are public, so you may also register them on routes of your own.

## Configuration

Every setting has a default.

| Variable | Default | Meaning |
|---|---|---|
| `MAILING_LIST_PREFIX` | `mailing-list` | The path the package's routes live under |
| `MAILING_LIST_SUBSCRIBE_ROUTE` | `true` | Whether `POST /{prefix}/{list}/subscribe` exists |
| `MAILING_LIST_SUBSCRIBE_PER_MINUTE` | `5` | Subscribe requests a minute from one IP address |
| `MAILING_LIST_CONFIRM_EXPIRES_DAYS` | `7` | How long a confirmation link works |
| `MAILING_LIST_CONFIRM_RESEND_MINUTES` | `10` | The least time between two confirmation emails |
| `MAILING_LIST_CONFIRM_SUBJECT` | `Confirm your subscription to {list}` | The built-in email's subject |
| `MAILING_LIST_PER_SECOND` | `10` | Campaign emails a second across workers; `0` for no limit |
| `MAILING_LIST_PRUNE_PENDING_DAYS` | `30` | How long an unconfirmed subscription is kept |
| `MAILCHIMP_API_KEY` | none | The Mailchimp API key, ending in its data center |

## Testing

Tests run on SQLite in memory:

```shell
cargo test --features sqlite,mailchimp,template-engine
```

PostgreSQL and MySQL run from `docker-compose.yml`:

```shell
docker compose up -d
MAILING_LIST_TEST_POSTGRES_URL=postgres://postgres:secret@127.0.0.1:55432/postgres \
MAILING_LIST_TEST_MYSQL_URL=mysql://root:secret@127.0.0.1:53306/mailing \
    cargo test --features postgres,mysql,mailchimp,template-engine
```

## Support

If laravel-mailing-list saves you time, you can support its development by getting one of my books. They're about Rust and Laravel Rust, written for Laravel developers: [axvi.dev/books](https://axvi.dev/books).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
this crate by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without
any additional terms or conditions.
