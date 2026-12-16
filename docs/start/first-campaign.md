---
title: A form and a first campaign
summary: Put a subscribe form on a page and send the first email to a list in Laravel Rust.
order: 2
---

# A form and a first campaign

## The form

The package has the route already. Put this in a template:

```html
<form method="post" action="/mailing-list/blog/subscribe">
    {{ csrf_field() }}
    <input type="hidden" name="source" value="footer">
    <input type="email" name="email" required>
    <button>Subscribe</button>
</form>
{% if session("mailing_list_status") %}<p>{{ session("mailing_list_status") }}</p>{% endif %}
```

A person who sends it gets an email with a link. Once they open it, they are subscribed.

## The campaign

```rust
let blog = lists::get("blog").await?;
let campaign = blog
    .campaign("New on the blog")
    .markdown("# Hi {{ subscriber.name }}\n\nThere is a new post.")
    .create()
    .await?;

campaign.send().await?;
```

`create` saves a draft and `send` puts it on the queue. Look at how it goes:

```shell
laravel mailing-list:status 1
```

Subscribe with your own address first and send yourself one.
