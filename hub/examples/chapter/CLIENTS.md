# Front ends for a chapter hub

A chapter hub is plumbing. It holds the chapter's people, committees, events, jobs and the record of what was decided. What people look at is a **client** of it, and any client can be swapped for another (`../../docs/PRD_CHAPTER_LEADS_ASKS.md` §3.1).

Every client reads the same **contract**: plain JSON under `/app/v1`, described at `/app/v1/openapi.json`. What a call returns depends on who is asking. With no credential it is the public view. With a person's chapter link token as a bearer it is that person's view.

This page shows two clients on one hub, and what building the second one taught us.

## The two clients

| | The hub's own pages | A separate chapter site |
|---|---|---|
| What it is | The pages the hub serves: the front page at `/`, a person's chapter page, the event view | A Next.js and Tailwind site with its own design, running as its own service |
| How it reads the hub | Calls the contract's view functions in-process | `fetch`es `/app/v1/chapter` over HTTP |
| Look | "Pole Flyer": plain sections, bridge prints | Its own hero, event cards and theme |
| Facts shown | The same: chapter name, headline, story, upcoming and recent events | The same |

**The hub's own front page is a client too.** It renders from the same view `GET /app/v1/chapter` returns. A test holds the page rendered from that view byte for byte equal to the page rendered from the stored content, so nothing the look needs is missing from the contract.

**The second client** is a fork of a chapter site written by a chapter volunteer (MIT-licensed, in its own repository). It was pointed at the hub by adding one adapter and an early return in each public loader:

- about 770 lines across 20 files for everything it does today (public pages, sign-in, My chapter), tests and a setup page included;
- no component changed;
- with the hub's address unset, the site behaves exactly as before.

In hub mode its home page, event pages and calendar feed show the hub's chapter. A person signs in through the hub's sign-in tool and gets a "My chapter" page: what needs them, what is theirs, what they back up, with buttons that ask the hub. Its own accounts and its organizer studio are off, because the hub weighs who is asking and the studio's screens are not ported onto the contract yet.

## Try it

```bash
# 1. A throwaway hub with an example chapter and a published front page.
HUB=/path/to/hub ./demo-hub.sh

# 2. Client one: the hub's own front page.
open http://127.0.0.1:18780/

# 3. The contract any other client reads.
curl -s http://127.0.0.1:18780/app/v1/chapter
curl -s -H "Authorization: Bearer <token>" http://127.0.0.1:18780/app/v1/me
```

To point a server-rendered site at it, give the site the hub's address and read `/app/v1/chapter` where it used to read its own database. A site that renders in the browser also needs its origin registered with the hub; that arrives with the sign-in tool (PRD §4.6, §4.7).

## What the second client taught us

Each of these is a gap in the contract, not in the client. They are tracked against the PRD.

| Gap | What happened | Where it is fixed |
|---|---|---|
| Events are prose | The front page's events are the chapter's own words ("Thu Dec 10, 6pm"). The hub also gives `date` and `starts_at` when the words read as a date. An event the hub can't date has no card on a site that sorts by time. | **Closed.** A lead lists one of the chapter's own events; it arrives marked `listed`, with its exact moment. Entries the front page's maintainer writes in words still work as before. |
| No picture, address or category | Event cards on the second site have slots for an image, a street address and a category. The hub had none of these. | **Closed for the address and the picture:** a listed event carries `address` and `image_url`. The hub has no categories. |
| Event ids name words, not records | A front page event's `id` is stable while its title and date are. Edit either and links to it break. | **Closed for listed events:** their `id` is the event's own and never changes. |
| One fixed time offset | The hub knows an offset from UTC, not a named zone. A client that wants daylight saving has to be told the zone itself. | Named time zones (PRD §7, still "not yet") |
| No partners or sponsors | The second site shows an event's sponsors. The hub doesn't hold them. | Not planned; stays the site's own, or a later slice |
| Nobody can sign in from the second site | Its accounts are its own, and the hub does not take a client's word for who someone is. | **Closed.** The second site signs people in through the hub's sign-in tool, checked end to end. |

## Signing people in

A client that wants a person's own view, or wants to act for them, sends them to the hub to sign in. The hub is **not an identity provider**: a session says only what the person showed the hub, and the hub weighs it as that on every call.

1. **The host registers the client** on the operator plane, with the exact addresses it may send people back to, and the web origins whose pages may call the contract from a browser:
   ```bash
   curl -s -X POST http://127.0.0.1:8782/admin/api/chapter/clients -H 'content-type: application/json' \
     -d '{"name":"Chapter site","redirect_uris":["https://site.example.org/auth/callback"],"origins":["https://site.example.org"]}'
   ```
   It answers with a `client_id`. `POST …/clients/<client_id>/revoke` ends every session it holds.

   **If the hub sits behind a proxy or tunnel,** tell it which header carries the visitor's address, so its per-visitor limits count real visitors: set `HUB_CLIENT_IP_HEADER` (for example `cf-connecting-ip` behind Cloudflare). Unset, the hub uses the last `X-Forwarded-For` hop, the one the nearest proxy added. It never trusts the first hop, which is whatever the visitor wrote.
2. **The client starts sign-in** with OAuth 2.1's authorization code and PKCE (S256). There is no client secret. `GET /.well-known/oauth-authorization-server` names the two routes.
3. **The person shows the hub it's them**, on the hub's own page: the address the chapter has for them (the hub mails a one-time link), or their chapter link.
4. **The client gets** an access token (one hour) and a refresh token (thirty days), and sends the access token as a bearer.

Three things a client must do:

- **Check `state`.** Send a fresh random `state` with each sign-in, keep it with the browser that started it, and refuse a callback whose `state` isn't that one. The hub's page asks the person to open their mailed link in the same browser but can't enforce it; your `state` check is what stops someone else's sign-in being finished in your user's browser.
- **Use each refresh token once.** A refresh (`grant_type=refresh_token`, with your `client_id`) answers with a new access token **and a new refresh token**. Keep the new one and drop the old. If an old one is ever presented again, the hub ends that whole session, for whoever holds it: it can't tell a thief from you. Don't fire two refreshes at once: **two tabs of one app refreshing at the same moment will end their own session**, because the second refresh reads as a reuse. Refresh behind a single lock shared by the tabs (a `BroadcastChannel`, a shared worker, or a server-side session as the chapter site does).
- **A started sign-in lasts 30 minutes.** The mailed link can take a few minutes to arrive.

What a session can do is what the person can do from their own chapter page. `GET /app/v1/me` says who the hub takes the caller to be, what they showed (`evidence`), and through which app.

A person ends every session from their chapter page ("Sign out everywhere"), or a client does it for them with `POST /app/v1/me/signout`. The button also ends every assistant's link and every chapter and job link already in their email, and gives them a new chapter link. An old preferences link keeps working for one thing only: stopping the email.

## Writing

Every write answers one of three ways:

| `result` | Status | Meaning |
|---|---|---|
| `recorded` | 200 | Done. `record_index` says where it is on the chapter's record. |
| `waiting` | 202 | The chapter's rules sent it to a second person. `proposal_id` names it; it shows on `GET /app/v1/proposals` for whoever can confirm it. |
| `refused` | 401, 403, 404, 409 | Not done. `error` says why, in plain words. |

Send an `Idempotency-Key` header with a write you may retry. A repeat with the same key returns the first answer and records nothing new.

- **One key, one request.** The same key on a different route or body is refused (422). Make a new key for each new thing you ask.
- **A repeat that arrives while the first is still running** is refused (409). Wait a moment and send it again; it then gets the first one's answer.
- Keys are kept for a day, per person.

**Moving an event.** `POST /app/v1/events/{event_id}/move` with `{"date": "2027-01-21", "time": "18:00"}`, in the chapter's own time. Leave `time` out to keep the time of day it has.

- The event keeps its id, and every open checklist item gets a new date with it. The people on them are emailed.
- `can_move` on the event says whether to draw the button.
- If the answer has `list_has_old_date: true`, the chapter's list was told the old date and the hub won't correct that by itself. Tell the lead. They send the new date with `POST /app/v1/events/{event_id}/broadcast` and `{"kind": "correction"}`.

## An agent as a client

A person can hand their own AI assistant the chapter. The hub speaks the Model Context Protocol at `POST /mcp`.

- **The person mints a link** for their assistant from their own chapter page ("Give it a link"), and gives the assistant the address and the key. In Claude Code:
  ```bash
  claude mcp add --transport http chapter https://<the hub>/mcp --header "Authorization: Bearer <the key>"
  ```
- **The assistant acts as that person,** and the hub records each thing it does as done by an agent (`agent_link`), not by the person. That holds for anything used at `/mcp`: a hosted assistant that signed in through the sign-in tool is an agent there too.
- **It is offered the tools of the roles its person holds:** a visitor's, a chapter person's, a lead's. Each tool is one route of this contract.
- **What an assistant on a link can't do:** plan an event, move one to another date, or add a milestone (each puts other people on jobs or changes their dates, and emails them; its person does those). Also: send a message to other people on its own (it waits for a person), and confirm something that is waiting for a second lead.
- **To cut it off,** the person presses "Sign out everywhere" on their chapter page. The link also stops after 30 days.

With no key at all, an agent gets the visitor's tools: read the public chapter, and ask to join.

## Rules for a client

- **Show and request. Never decide.** If the hub didn't say it, don't show it as fact.
- **Don't cache a person's view** for anyone else. Answers are `no-store` because they depend on who asked.
- **Ask `GET /app/v1/me` first.** It answers `signed_in: false` for a visitor, without an error.
- **A 401 means the credential wasn't accepted,** not that the person is a visitor. Don't fall back to the public view silently.
- **Keep protocol words off the screen.** The contract uses none, so a client has none to leak.
- **`mine`, `can_close`, `can_move` and `can_edit` are for drawing a screen.** The hub decides again on every write. Hide a button if you like; never treat it as permission.
- **Show `waiting` as waiting.** The act hasn't happened. Say who can confirm it.
