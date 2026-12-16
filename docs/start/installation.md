---
title: Installation
summary: Add mailing lists to a Laravel Rust application, from the crate to the queue worker.
order: 1
---

# Installation

You need Laravel Rust 0.4 and Rust 1.99 or later.

```toml
[dependencies]
laravel-mailing-list = "0.4"
```

## Name your lists

In `src/app.rs`:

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

`blog` is the list's key. It goes into addresses and the database, so keep it short and don't change it. The name is what people
read.

```shell
laravel migrate
```

## Run the queue

Campaigns go out from queued jobs, so a worker must run:

```shell
laravel queue:work
```

Delete subscriptions that nobody confirmed once a day, in `src/console/mod.rs`:

```rust
#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("mailing-list:prune").daily();
}
```

## Behind a load balancer

If it ends TLS for you, set up
[trusted proxies](https://github.com/laravel/rust-framework/blob/0.x/docs/middleware.md#trusting-proxies). The links in emails are signed
for `https`, and without it they are refused.

Next: [a form and a first campaign](first-campaign.md).
