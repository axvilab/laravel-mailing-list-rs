---
title: Laravel Mailing List
summary: Mailing lists inside a Laravel Rust application, with confirmed subscriptions and campaigns sent by your own mailer.
order: 1
---

# Laravel Mailing List

People subscribe on your site and confirm by email. You write to them all with your own mailer. They leave with one
click.

```rust
let campaign = blog
    .campaign("New on the blog")
    .markdown("# Hi {{ subscriber.name }}\n\nThere is a new post.")
    .create()
    .await?;

campaign.send().await?;
```

The addresses stay in your database, and no service charges you for each subscriber.

## What it does

- [Subscribe forms](guide/subscribing.md) with a confirmation email, and a record of when and where a person agreed.
- [Campaigns](guide/campaigns.md) in Markdown or HTML that [never reach anyone twice](guide/interrupted.md), even when the server stops
  halfway.
- [One-click unsubscribe](guide/unsubscribing.md), as Gmail and Yahoo ask of those who write to many.
- [A list of addresses](guide/suppression.md) that never get anything again.
- [Import and export](guide/import.md) as CSV.
- [Mailchimp lists](guide/mailchimp.md) behind the same calls.
- [Texts your team edits](guide/template-engine.md), in several languages.

It works on SQLite, PostgreSQL, MySQL and MariaDB.

Next: [install it](start/installation.md).
