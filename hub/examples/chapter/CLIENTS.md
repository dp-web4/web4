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

- about 290 lines across 10 files, 160 of them the adapter and 74 its tests;
- no component changed;
- with the hub's address unset, the site behaves exactly as before.

In hub mode its home page, event pages and calendar feed show the hub's chapter. Its own sign-in and organizer studio are off, because the hub weighs who is asking.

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
| Events are prose | The front page's events are the chapter's own words ("Thu Dec 10, 6pm"). The hub now also gives `date` and `starts_at` when the words read as a date. An event the hub can't date has no card on a site that sorts by time. | Listed events with real dates (PRD §4.3) |
| No picture, address or category | Event cards on the second site have slots for an image, a street address and a category. The hub has none of these, so the cards show the title, date and place only. | Listed events' public details (PRD §4.3) |
| Event ids name words, not records | A front page event's `id` is stable while its title and date are. Edit either and links to it break. | Listed events have their own ids (PRD §4.3) |
| One fixed time offset | The hub knows an offset from UTC, not a named zone. A client that wants daylight saving has to be told the zone itself. | Named time zones (PRD §7, still "not yet") |
| No partners or sponsors | The second site shows an event's sponsors. The hub doesn't hold them. | Not planned; stays the site's own, or a later slice |
| Nobody can sign in from the second site | Its accounts are its own, and the hub does not take a client's word for who someone is. | The sign-in tool (PRD §4.7) |

## Rules for a client

- **Show and request. Never decide.** If the hub didn't say it, don't show it as fact.
- **Don't cache a person's view** for anyone else. Answers are `no-store` because they depend on who asked.
- **Ask `GET /app/v1/me` first.** It answers `signed_in: false` for a visitor, without an error.
- **A 401 means the credential wasn't accepted,** not that the person is a visitor. Don't fall back to the public view silently.
- **Keep protocol words off the screen.** The contract uses none, so a client has none to leak.
