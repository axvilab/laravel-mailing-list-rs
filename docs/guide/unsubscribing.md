---
title: Unsubscribing
summary: How people leave a list with one click, and how to take them off or erase them yourself.
order: 2
---

# Unsubscribing

Every campaign email has a link at its foot, and headers that put an "Unsubscribe" button beside the sender in Gmail and Yahoo. You
do nothing for either.

The link never expires. It opens a page with a button, so a mail scanner that opens every link takes nobody off.

## From your code

```rust
blog.unsubscribe("ann@example.com").await?;
blog.forget("ann@example.com").await?;
```

`unsubscribe` keeps the record that the person was there and left. `forget` erases it all, for somebody who asks you to delete their
data.

Somebody who leaves while a campaign is going out doesn't get their copy.
