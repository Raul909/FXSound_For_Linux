#!/usr/bin/env python3
"""Push the Snap Store listing from this repository.

snapcraft.io takes a snap's title, description, icon, screenshots and banner
from its dashboard, not from each upload, so releases alone leave the listing
as it was first set up. This replaces all of it from the repo:

  text    title, summary, description, licence  <- snap/snapcraft.yaml
  links   website, contact (+ source, issues)   <- snap/snapcraft.yaml
  search  categories, keywords                   <- CATEGORIES, KEYWORDS below
  images  icon                                   <- snap/gui/fxsound-linux.png
          screenshots (in this order)            <- docs/screenshots/{overview,equalizer,effects,microphone,settings}.png
          banner (1920x640)                      <- docs/snap-store-banner.png

It talks to the same dashboard endpoints as `snapcraft upload-metadata`
(which only handles text and the icon), with the credentials CI publishes
with: SNAPCRAFT_STORE_CREDENTIALS, from `snapcraft export-login`.

The store reviews every metadata update and answers a refused one only by
email ("rejected as they were found to be in violation of the Store terms of
service"), while the API calls here still succeed. So this first reads the
listing the dashboard holds and sends only the parts that differ, then reads
it back and fails if the store did not take them.

Usage: SNAPCRAFT_STORE_CREDENTIALS=... scripts/snap-store-listing.py [--dry-run | --check]
  --dry-run  print what would be sent; no credentials needed
  --check    compare the listing the store holds with the repo; change nothing
Needs: pip install craft-store pyyaml
"""
import difflib
import hashlib
import json
import pathlib
import sys
import time
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
SNAP = "fxsound-linux"
DASHBOARD = "https://dashboard.snapcraft.io"
MEDIA = [  # (type, key, file)
    ("icon", "icon", "snap/gui/fxsound-linux.png"),
    ("screenshot", "screenshot-overview", "docs/screenshots/overview.png"),
    ("screenshot", "screenshot-equalizer", "docs/screenshots/equalizer.png"),
    ("screenshot", "screenshot-effects", "docs/screenshots/effects.png"),
    ("screenshot", "screenshot-microphone", "docs/screenshots/microphone.png"),
    ("screenshot", "screenshot-settings", "docs/screenshots/settings.png"),
    ("banner", "banner", "docs/snap-store-banner.png"),
]
MAX_BYTES = 2 * 1024 * 1024  # the store's limit per image
# Primary first. Slugs as snapcraft.io lists them.
CATEGORIES = ["music-and-audio", "utilities"]
# "Proposed keywords to facilitate search" (dashboard API). Only words that
# describe the app; no other products' names.
KEYWORDS = ["equalizer", "eq", "bass boost", "bass booster", "sound enhancer",
            "audio enhancer", "audio effects", "3d surround", "pipewire", "fxsound",
            "noise suppression", "noise cancellation", "microphone", "voice"]
JSON = {"Content-Type": "application/json", "Accept": "application/json"}


def public_info():
    req = urllib.request.Request(
        f"https://api.snapcraft.io/v2/snaps/info/{SNAP}?fields=title,summary,media,license,links,categories",
        headers={"Snap-Device-Series": "16"},
    )
    with urllib.request.urlopen(req, timeout=30) as resp:
        return json.load(resp)


def describe(info):
    snap = info["snap"]
    print(f"  title:   {snap.get('title')}")
    print(f"  summary: {snap.get('summary')}")
    print(f"  licence: {snap.get('license')}")
    for kind, urls in (snap.get("links") or {}).items():
        print(f"  {kind + ':':<9}{' '.join(urls)}")
    print(f"  categories: {', '.join(c['name'] for c in snap.get('categories') or [])}")
    for m in snap.get("media", []):
        print(f"  {m['type']:<10} {m['width']}x{m['height']}  {m['url'].rsplit('/', 1)[-1]}")


def store_client():
    import craft_store

    return craft_store.UbuntuOneStoreClient(
        base_url=DASHBOARD,
        storage_base_url="https://storage.snapcraftcontent.com",
        auth_url="https://login.ubuntu.com",
        endpoints=craft_store.endpoints.U1_SNAP_STORE,
        application_name="snapcraft",
        user_agent="fxsound-linux store listing",
        environment_auth="SNAPCRAFT_STORE_CREDENTIALS",
    )


def held(client):
    """The listing as the dashboard holds it: only what the store's review
    let through, and also what the public API leaves out (keywords, image
    hashes)."""
    stored = client.request("GET", f"{DASHBOARD}/dev/api/snaps/info/{SNAP}", headers=JSON).json()
    stored["images"] = client.request(
        "GET", f"{DASHBOARD}/dev/api/snaps/{stored['snap_id']}/binary-metadata", headers=JSON).json()
    return stored


def images_by_type(items):
    """{type: [hash, ...]}, screenshots in their order."""
    grouped = {}
    for item in items:
        grouped.setdefault(item["type"], []).append(item["hash"])
    return grouped


def parts(meta, text, info, files):
    """The listing in parts, each sent in a request of its own: the store
    refuses a whole request over one field it doesn't take, so a refusal
    costs only that part. Each part is (name, method, endpoint, request,
    the value the repo wants, the value the dashboard holds)."""
    links = {"website": [meta["website"]], "contact": [meta["contact"]],
             "source": [meta["source-code"]], "issues": [meta["issues"]]}
    found = [(field, "PUT", "metadata", {"json": {field: value}}, value.strip(),
              lambda s, f=field: (s.get(f) or "").strip())
             for field, value in text.items()]
    # website, contact, categories and keywords are documented fields of the
    # dashboard metadata API (https://dashboard.snapcraft.io/docs/reference/v1/snap.html);
    # `links` is what snapcraft.io's own listing form sends, and the only way
    # to set the source and issues links.
    found += [
        ("website and contact", "PUT", "metadata",
         {"json": {"website": meta["website"], "contact": meta["contact"]}},
         [meta["website"], meta["contact"]], lambda s: [s.get("website"), s.get("contact")]),
        ("categories", "POST", "metadata", {"json": {"categories": CATEGORIES}},
         CATEGORIES, lambda s: [c["name"] for c in (s.get("categories") or {}).get("items", [])]),
        ("keywords", "PUT", "metadata", {"json": {"keywords": KEYWORDS}},
         KEYWORDS, lambda s: s.get("keywords") or []),
        ("source and issues links", "PUT", "metadata", {"json": {"links": {**links, "donations": []}}},
         links, lambda s: {k: v for k, v in (s.get("links") or {}).items() if v}),
        # PUT replaces the whole set: any image not listed is removed.
        ("images", "PUT", "binary-metadata",
         {"data": {"info": json.dumps(info)}, "files": files, "headers": {"Accept": "application/json"}},
         images_by_type(info), lambda s: images_by_type(s.get("images") or [])),
    ]
    return found


def stale(listing, stored):
    """The parts the store holds differently from the repo."""
    return [part for part in listing if part[5](stored) != part[4]]


def show(part, stored):
    name, *_, want, have_of = part
    have = have_of(stored)
    if isinstance(want, str) and "\n" in want + have:
        lines = difflib.unified_diff(have.splitlines(), want.splitlines(), "store", "repo",
                                     lineterm="", n=0)
        print(f"  {name}:\n" + "\n".join(f"    {line}" for line in lines))
    else:
        print(f"  {name}:\n    store: {json.dumps(have, ensure_ascii=False)}\n"
              f"    repo:  {json.dumps(want, ensure_ascii=False)}")


def main():
    import yaml

    dry_run = "--dry-run" in sys.argv
    check = "--check" in sys.argv
    meta = yaml.safe_load((ROOT / "snap/snapcraft.yaml").read_text())
    text = {k: meta[k] for k in ("title", "summary", "description", "license") if k in meta}

    info, files = [], {}
    for kind, key, rel in MEDIA:
        data = (ROOT / rel).read_bytes()
        if len(data) > MAX_BYTES:
            sys.exit(f"{rel} is {len(data)} bytes; the store takes at most {MAX_BYTES}")
        info.append({"type": kind, "key": key, "filename": pathlib.Path(rel).name,
                     "hash": hashlib.sha256(data).hexdigest()})
        files[key] = (pathlib.Path(rel).name, data, "image/png")
    listing = parts(meta, text, info, files)

    current = public_info()
    snap_id = current["snap-id"]
    print(f"Listing now ({SNAP}, {snap_id}):")
    describe(current)
    if dry_run:
        print("The listing in the repo (sent where it differs from the store's):")
        for k, v in text.items():
            print(f"  {k}: {v if k != 'description' else v.splitlines()[0] + ' ...'}")
        for name, _, endpoint, request, *_ in listing[len(text):]:
            body = request.get("json") or [i["filename"] for i in info]
            print(f"  {name}: {json.dumps(body, ensure_ascii=False)}")
        return

    client = store_client()
    stored = held(client)
    todo = stale(listing, stored)
    if not todo:
        print("The store already holds the listing as it is in the repo; nothing to send.")
        return
    print("Differs from the repo:")
    for part in todo:
        show(part, stored)
    if check:
        sys.exit(1)

    # Only what differs is sent: every metadata update goes through the
    # store's review, and resending unchanged parts only gives it more to
    # refuse (1.5.0's push drew a "violation of the Store terms of service"
    # rejection while every part it changed was taken).
    for name, method, endpoint, request, *_ in todo:
        try:
            client.request(method, f"{DASHBOARD}/dev/api/snaps/{snap_id}/{endpoint}",
                           **{"headers": JSON, **request})
            print(f"Sent {name}.")
        except Exception as err:  # noqa: BLE001 - report it, send the rest
            print(f"::error::{name} not sent: {err}")

    # The API takes every update and the review answers by email later; a
    # refused update never reaches the dashboard's copy, so that is where to
    # see whether the review let everything through. It answers within a
    # minute or so; give it a few.
    for waited in range(30, 181, 30):
        time.sleep(30)
        stored = held(client)
        left = stale(todo, stored)
        if not left:
            print(f"After {waited} s the store holds everything sent.")
            print("Listing as the store now serves it (the public API can lag a few minutes):")
            describe(public_info())
            return
    print("Still differs from the repo:")
    for part in left:
        show(part, stored)
    sys.exit("::error::The store did not take the parts above: its review refused them or "
             "still holds them. The email from the Snap Store, or the snap's page on "
             "dashboard.snapcraft.io, says which and why. Its review is known to refuse "
             "some text that is not plain ASCII: https://forum.snapcraft.io/t/53150")


if __name__ == "__main__":
    main()
