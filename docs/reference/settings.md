---
title: Settings
summary: Every setting of Laravel Mailing List and its default.
order: 1
---

# Settings

In `.env`:

| Variable | Default | What it does |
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

## Features of the crate

| Feature | What it adds |
|---|---|
| `mailchimp` | [lists in Mailchimp](../guide/mailchimp.md) |
| `template-engine` | [texts your team edits](../guide/template-engine.md) |
| `sqlite`, `postgres`, `mysql` | that driver, if nothing else in your application names one |
