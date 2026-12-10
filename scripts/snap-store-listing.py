#!/usr/bin/env python3
"""Push the Snap Store listing from this repository.

snapcraft.io takes a snap's title, description, icon, screenshots and banner
from its dashboard, not from each upload, so releases alone leave the listing
as it was first set up. This replaces all of it from the repo:

  text    title, summary, description, licence  <- snap/snapcraft.yaml
  links   website, source, issues, contact      <- snap/snapcraft.yaml
  categories                                     <- CATEGORIES below
  images  icon                                   <- snap/gui/fxsound-linux.png
          screenshots (in this order)            <- docs/screenshots/{overview,equalizer,effects,settings}.png
          banner (1920x640)                      <- docs/snap-store-banner.png

It talks to the same dashboard endpoints as `snapcraft upload-metadata`
(which only handles text and the icon), with the credentials CI publishes
with: SNAPCRAFT_STORE_CREDENTIALS, from `snapcraft export-login`.

Usage: SNAPCRAFT_STORE_CREDENTIALS=... scripts/snap-store-listing.py [--dry-run]
Needs: pip install craft-store pyyaml
"""
import hashlib
import json
import pathlib
import sys
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
SNAP = "fxsound-linux"
DASHBOARD = "https://dashboard.snapcraft.io"
MEDIA = [  # (type, key, file)
    ("icon", "icon", "snap/gui/fxsound-linux.png"),
    ("screenshot", "screenshot-overview", "docs/screenshots/overview.png"),
    ("screenshot", "screenshot-equalizer", "docs/screenshots/equalizer.png"),
    ("screenshot", "screenshot-effects", "docs/screenshots/effects.png"),
    ("screenshot", "screenshot-settings", "docs/screenshots/settings.png"),
    ("banner", "banner", "docs/snap-store-banner.png"),
]
MAX_BYTES = 2 * 1024 * 1024  # the store's limit per image
# Primary first. Slugs as snapcraft.io lists them.
CATEGORIES = ["music-and-audio", "utilities"]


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


def main():
    import yaml

    dry_run = "--dry-run" in sys.argv
    meta = yaml.safe_load((ROOT / "snap/snapcraft.yaml").read_text())
    text = {k: meta[k] for k in ("title", "summary", "description", "license") if k in meta}
    # The same shape snapcraft.io's own listing form sends.
    extras = {
        "links": {
            "website": [meta["website"]],
            "source": [meta["source-code"]],
            "issues": [meta["issues"]],
            "contact": [meta["contact"]],
            "donations": [],
        },
        "categories": CATEGORIES,
    }

    info, files = [], {}
    for kind, key, rel in MEDIA:
        data = (ROOT / rel).read_bytes()
        if len(data) > MAX_BYTES:
            sys.exit(f"{rel} is {len(data)} bytes; the store takes at most {MAX_BYTES}")
        info.append({"type": kind, "key": key, "filename": pathlib.Path(rel).name,
                     "hash": hashlib.sha256(data).hexdigest()})
        files[key] = (pathlib.Path(rel).name, data, "image/png")

    current = public_info()
    snap_id = current["snap-id"]
    print(f"Listing now ({SNAP}, {snap_id}):")
    describe(current)
    print("Will set:")
    for k, v in text.items():
        print(f"  {k}: {v if k != 'description' else v.splitlines()[0] + ' ...'}")
    for kind, urls in extras["links"].items():
        if urls:
            print(f"  {kind}: {' '.join(urls)}")
    print(f"  categories: {', '.join(CATEGORIES)}")
    for item in info:
        print(f"  {item['type']:<10} {item['filename']}")
    if dry_run:
        return

    import craft_store

    client = craft_store.UbuntuOneStoreClient(
        base_url=DASHBOARD,
        storage_base_url="https://storage.snapcraftcontent.com",
        auth_url="https://login.ubuntu.com",
        endpoints=craft_store.endpoints.U1_SNAP_STORE,
        application_name="snapcraft",
        user_agent="fxsound-linux store listing",
        environment_auth="SNAPCRAFT_STORE_CREDENTIALS",
    )
    # PUT replaces: text first, then the full media set in one request (any
    # image not listed here is removed, which is what drops the old ones).
    client.request("PUT", f"{DASHBOARD}/dev/api/snaps/{snap_id}/metadata", json=text,
                   headers={"Content-Type": "application/json", "Accept": "application/json"})
    print("Text updated.")
    # Links and categories go separately, so that a store-side change to
    # these fields can only cost us them, never the text and images.
    try:
        client.request("PUT", f"{DASHBOARD}/dev/api/snaps/{snap_id}/metadata", json=extras,
                       headers={"Content-Type": "application/json", "Accept": "application/json"})
        print("Links and categories updated.")
    except Exception as err:  # noqa: BLE001 — report and carry on with the images
        print(f"::warning::Links and categories not updated: {err}")
    client.request("PUT", f"{DASHBOARD}/dev/api/snaps/{snap_id}/binary-metadata",
                   data={"info": json.dumps(info)}, files=files,
                   headers={"Accept": "application/json"})
    print("Images updated.")

    print("Listing as the store now serves it (the public API can lag a few minutes):")
    describe(public_info())


if __name__ == "__main__":
    main()
