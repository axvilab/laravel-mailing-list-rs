<p align="center">
  <img src="https://raw.githubusercontent.com/axvilab/laravel-mailing-list-rs/main/assets/logo.png" alt="laravel-mailing-list" width="128">
</p>

# laravel-mailing-list

[![Crates.io](https://img.shields.io/crates/v/laravel-mailing-list.svg)](https://crates.io/crates/laravel-mailing-list)
[![Docs.rs](https://docs.rs/laravel-mailing-list/badge.svg)](https://docs.rs/laravel-mailing-list)
[![CI](https://github.com/axvilab/laravel-mailing-list-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/axvilab/laravel-mailing-list-rs/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

Mailing lists inside a [Laravel Rust](https://crates.io/crates/laravel-rust) application: people subscribe and confirm, you
write to them with your own mailer, and they leave with one click. The addresses stay in your database.

```rust
let campaign = blog
    .campaign("New on the blog")
    .markdown("# Hi {{ subscriber.name }}\n\nThere is a new post.")
    .create()
    .await?;

campaign.send().await?;
```

## Features

- A ready subscribe route, a confirmation email and a record of each person's consent
- Campaigns in Markdown or HTML that never reach anyone twice, even after a crash
- One-click unsubscribe, as Gmail and Yahoo ask
- A limit on emails a second, over all workers
- A list of addresses that get nothing
- CSV import and export
- Mailchimp lists behind the same calls, with the feature `mailchimp`
- Pages and emails in your visitors' languages, from your application's `lang` files
- Texts your team edits in several languages, with the feature `template-engine`
- SQLite, PostgreSQL, MySQL and MariaDB

## Installation

```toml
[dependencies]
laravel-mailing-list = "0.5"
```

Name your lists in `src/app.rs`:

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(
            MailingListServiceProvider::new()
                .list("blog", List::local().name("AxVi blog"))
                .list("product", List::local().name("Product news")),
        );
    })
```

Run `laravel migrate` and a queue worker. [The first steps](https://github.com/axvilab/laravel-mailing-list-rs/blob/main/docs/start/first-campaign.md) go on with a form and a campaign.

## Documentation

- [Start](https://github.com/axvilab/laravel-mailing-list-rs/blob/main/docs/index.md)
- [Subscribing](https://github.com/axvilab/laravel-mailing-list-rs/blob/main/docs/guide/subscribing.md) and [unsubscribing](https://github.com/axvilab/laravel-mailing-list-rs/blob/main/docs/guide/unsubscribing.md)
- [Campaigns](https://github.com/axvilab/laravel-mailing-list-rs/blob/main/docs/guide/campaigns.md)
- [Mailchimp](https://github.com/axvilab/laravel-mailing-list-rs/blob/main/docs/guide/mailchimp.md)
- [Settings](https://github.com/axvilab/laravel-mailing-list-rs/blob/main/docs/reference/settings.md), [commands](https://github.com/axvilab/laravel-mailing-list-rs/blob/main/docs/reference/commands.md) and [events](https://github.com/axvilab/laravel-mailing-list-rs/blob/main/docs/reference/events.md)
- [Every page](https://github.com/axvilab/laravel-mailing-list-rs/tree/main/docs)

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
