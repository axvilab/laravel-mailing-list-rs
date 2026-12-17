---
title: Campaigns
summary: Write an email in Markdown or HTML, send it to a whole list and see how it goes.
order: 3
---

# Campaigns

```rust
let campaign = blog
    .campaign("New on the blog: four packages")
    .markdown(
        "# Hi {% if subscriber.name %}{{ subscriber.name }}{% else %}there{% endif %}\n\n\
         I wrote about [four packages for Laravel Rust](https://axvi.dev/blog/four-packages-for-laravel-rust).",
    )
    .create()
    .await?;

campaign.send().await?;
```

It goes to everyone who has confirmed. Use `.html(..)` in place of `.markdown(..)` for HTML.

## What the text can use

| Variable | What it is |
|---|---|
| `subscriber.name`, `subscriber.email` | the person |
| `list.name` | the list |
| `unsubscribe_url` | their own link; the foot of the email has it anyway |

Names are escaped, so a subscriber called `<script>` stays text.

`create` tries the text on a made-up person first. A mistake in it fails there, with the line, and not halfway through
the list.

The plain-text part is made from the HTML. To write it yourself add `.text(..)`.

## Look at it first

```rust
let preview = campaign.preview("Ann", "ann@example.com").await?;
let page = mail::render(preview.clone()).await?;
mail::to("me@example.com").send(preview).await?;
```

`preview` is the mail as that person would get it. `mail::render` gives its HTML for a page, and sending it makes a test copy for
yourself. Nobody on the list gets anything, and the unsubscribe link of a preview leads to the home page.

## How fast

Ten emails a second over all workers, so your mail provider doesn't turn you away. Set another number in
`MAILING_LIST_PER_SECOND`.

## How it goes

```rust
let stats = campaign.stats().await?;
campaign.cancel().await?;
```

`stats` counts the copies that wait, are on their way, were sent, failed or were skipped. `cancel` stops those nobody has taken
yet. When the last one is done, the event [`CampaignFinished`](../reference/events.md) comes.

A campaign is sent once. Calling `send` again is refused.
