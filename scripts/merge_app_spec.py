#!/usr/bin/env python3
"""Merges .do/app.yaml into the spec the live app has.

Usage: merge_app_spec.py REPOSITORY_SPEC LIVE_SPEC > MERGED_SPEC

The repository decides what it names. Everything else in the live spec stays:
encrypted values, variables that were only set in the dashboard, and the size
and number of instances, because those cost money.
"""

import sys

import yaml

LIVE_DECIDES = {"instance_size_slug", "instance_count"}
# What identifies an entry of a list.
NAMES = ("key", "name", "domain", "rule")


def name_of(entry):
    if isinstance(entry, dict):
        return next((entry[name] for name in NAMES if name in entry), None)
    return None


def merge(wanted, live):
    if isinstance(wanted, dict) and isinstance(live, dict):
        if "value" in live and "key" in wanted and "value" not in wanted:
            # A variable that is set in the dashboard, encrypted or not.
            return live
        merged = dict(live)
        for key, value in wanted.items():
            if key not in live:
                merged[key] = value
            elif key not in LIVE_DECIDES:
                merged[key] = merge(value, live[key])
        return merged
    if isinstance(wanted, list) and isinstance(live, list):
        if any(name_of(entry) is None for entry in wanted + live):
            return wanted or live
        old = {name_of(entry): entry for entry in live}
        merged = [merge(entry, old.pop(name_of(entry), {})) for entry in wanted]
        return merged + list(old.values())
    return wanted


def check_secrets(spec, warn):
    """Drops secrets without a value, and refuses any that is not encrypted."""
    for owner in [spec, *spec.get("services", []), *spec.get("jobs", [])]:
        kept = []
        for env in owner.get("envs", []):
            if env.get("type") == "SECRET":
                value = env.get("value")
                if not value:
                    warn(f"{env['key']} has no value in the live app, so it stays unset")
                    continue
                if not value.startswith("EV["):
                    raise ValueError(f"{env['key']} is not encrypted in the live spec")
            kept.append(env)
        if "envs" in owner:
            owner["envs"] = kept


def changes(old, new, path=""):
    """Paths that differ. Never the values, because the log is public."""
    if isinstance(old, dict) and isinstance(new, dict):
        for key in sorted({*old, *new}):
            yield from changes(old.get(key), new.get(key), f"{path}.{key}" if path else key)
    elif isinstance(old, list) and isinstance(new, list) and None not in map(name_of, old + new):
        before, after = ({name_of(entry): entry for entry in side} for side in (old, new))
        for name in sorted({*before, *after}):
            yield from changes(before.get(name), after.get(name), f"{path}[{name}]")
    elif (old or None) != (new or None):
        yield path


def main(wanted_path, live_path):
    with open(wanted_path) as wanted_file, open(live_path) as live_file:
        wanted, live = yaml.safe_load(wanted_file), yaml.safe_load(live_file)
    if wanted["name"] != live["name"]:
        sys.exit(f"error: the live app is called {live['name']}, not {wanted['name']}")
    merged = merge(wanted, live)
    try:
        check_secrets(merged, lambda text: print(f"warning: {text}", file=sys.stderr))
    except ValueError as error:
        sys.exit(f"error: {error}")
    differences = list(changes(live, merged))
    print("Changed settings:", *differences or ["none"], sep="\n  ", file=sys.stderr)
    yaml.safe_dump(merged, sys.stdout, sort_keys=False)


if __name__ == "__main__":
    main(*sys.argv[1:])
