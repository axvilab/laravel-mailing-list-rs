---
title: Mailchimp
summary: Keep a list in a Mailchimp audience and use it with the same calls.
order: 7
---

# Mailchimp

If your list lives in Mailchimp already, name its audience:

```toml
laravel-mailing-list = { version = "0.5", features = ["mailchimp"] }
```

```rust
MailingListServiceProvider::new()
    .list("blog", List::local())
    .list("product", List::mailchimp("a1b2c3d4e5").name("Product news"))
```

```ini
MAILCHIMP_API_KEY=0123456789abcdef-us21
```

[Subscribing](subscribing.md), leaving and asking about a person work as on a list of your own. Mailchimp sends the
confirmation.

Write campaigns, import and export in Mailchimp itself: the package does that only for its own lists.

**`forget` is for good.** Mailchimp deletes the person and doesn't take the address from the API again. They can come back only
through a Mailchimp form.

## When Mailchimp doesn't answer

A request is tried again after a network error, `429` or `5xx`. Any other refusal is an error with Mailchimp's own words, such as
`Forgotten Email Not Subscribed`.
