---
title: Texts your team edits
summary: Let people change the confirmation email and campaigns in several languages, without a deploy.
order: 8
---

# Texts your team edits

With [laravel-template-engine](https://crates.io/crates/laravel-template-engine) the texts live in the database, in every language
you need:

```toml
laravel-mailing-list = { version = "0.4", features = ["template-engine"] }
```

```rust
providers.add(laravel_template_engine::TemplateEngineServiceProvider::new());
providers.add(
    MailingListServiceProvider::new()
        .with_template_engine()
        .list("blog", List::local().name("AxVi blog")),
);
```

## The confirmation

```shell
laravel template-engine:install-defaults
```

makes a template of the type `mailing-list.confirm` to begin from. While it is active, it is sent in place of the built-in email, in the
subscriber's language.

## A campaign

Write a template of the type `mailing-list.campaign`, leave it inactive, and send it by its key:

```rust
blog.campaign("December issue").template(template_id).create().await?.send().await?;
```

Everyone gets it in their own language.
