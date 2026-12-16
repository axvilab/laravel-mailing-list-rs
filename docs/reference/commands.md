---
title: Commands
summary: The console commands of Laravel Mailing List.
order: 2
---

# Commands

| Command | What it does |
|---|---|
| `mailing-list:import {list} {file} --subscribed\|--send-confirmation` | Imports a CSV |
| `mailing-list:export {list}` | Prints a list as CSV |
| `mailing-list:send {campaign}` | Starts sending a draft |
| `mailing-list:status {campaign}` | Shows where its copies stand |
| `mailing-list:resend-unknown {campaign}` | Mails the unknown copies again |
| `mailing-list:retry-failed {campaign}` | Tries the refused copies again |
| `mailing-list:suppress {email} [--note=..]` | Adds an address to the suppression list |
| `mailing-list:prune` | Deletes subscriptions nobody confirmed in time |

`{campaign}` is the campaign's key and `{list}` the list's. `laravel help mailing-list:import` shows a command's options.
