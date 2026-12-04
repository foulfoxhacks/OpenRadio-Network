# Live audio feed providers

Open-Radio Network lists live audio that independent providers stream from their own receivers.
The site links to the provider's HTTPS stream and the listener's browser plays it directly. Nothing
is relayed, re-streamed or recorded by Open-Radio Network.

## Requirements

- You operate the receiver and control the stream.
- The transmissions are unencrypted, and sharing them is permitted where you live.
- The stream is your own: not relayed from Broadcastify, a scanner app or another service.
- The stream is served over HTTPS (MP3 `audio/mpeg` or AAC `audio/aac`).
- You can pause or withdraw the feed at any time.

## Review

1. Apply with the **Feed provider application** issue form.
2. A maintainer checks the authorization answers and that the stream plays.
3. The maintainer adds `data/seed/feeds/<slug>.json` in a pull request. The record states the
   authorization basis and the review date. The site will not load a feed without them, and CI
   fails on a feed that does not validate.

## Record format

```json
{
  "slug": "example-county-fire",
  "name": "Example County Fire Dispatch",
  "region": "US-OH",
  "counties": ["example-county"],
  "systems": ["marcs-ip"],
  "category": "fire",
  "provider": "Provider display name",
  "stream_url": "https://stream.example.net/fire.mp3",
  "format": "audio/mpeg",
  "status": "authorized",
  "authorization_basis": "Provider's own receiver; unencrypted; provider attests sharing is lawful in Ohio",
  "eligibility_reviewed_at": "2026-12-04",
  "provenance": [{"source_id": "openradio-community", "observed_at": "2026-12-04", "notes": "issue #N"}]
}
```

- `category`: `public_safety`, `law`, `fire`, `ems`, `aviation`, `rail`, `marine`, `weather`,
  `amateur` or `other`.
- `status`: `authorized` once reviewed, `live` when the provider reports it on air, `paused` when
  the provider withdraws it for now (the page stays and the player is hidden).
- `counties` are county slugs within `region`; `systems` are system slugs.

## Not offered yet

Call archives, alerts and listener counts need the planned receiver network (ROADMAP phase 4).
