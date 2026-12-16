---
title: Subscribing
summary: The ready subscribe route, a form of your own and what is kept about each person.
order: 1
---

# Subscribing

## The ready route

`POST /mailing-list/{list}/subscribe` takes `email`, and `name` and `source` if you send them. It answers as it was asked:

| Who asks | The answer |
|---|---|
| a form | back to the page, with the message in the flash `mailing_list_status` |
| htmx | `<p class="mailing-list-pending" role="status">...</p>` |
| a client that wants JSON | `{ "status": "pending", "message": "..." }` |

It lets five requests a minute through from one IP address.

## Your own route

Turn the ready one off with `MAILING_LIST_SUBSCRIBE_ROUTE=false`, and call the list:

```rust
let outcome = blog
    .subscribe(
        Subscription::new(&form.email)
            .name(&form.name)
            .locale("en")
            .source("pricing-page")
            .ip(request.ip().to_string()),
    )
    .await?;
```

`Subscribed::Pending` means the person has to look in their inbox. `Subscribed::AlreadySubscribed` means nothing was sent.

## The confirmation

The link in the email works for seven days. An old one leads to a page that asks to subscribe again. Asking again sends the
email again, at most once in ten minutes, so the form can't be used to flood somebody's inbox.

## What is kept

For each subscription: the address, the name and the language, where the person came from, their IP address, and when they asked and
confirmed. That is your record of their consent.

`Ann@Example.com` and `ann@example.com` are one person. One person on two lists is two subscriptions.

## Ask about a person

```rust
let status = blog.status("ann@example.com").await?;
let subscribed = blog.is_subscribed("ann@example.com").await?;
```

`status` is `Pending`, `Subscribed` or `Unsubscribed`, or `None` for somebody the list doesn't know.
