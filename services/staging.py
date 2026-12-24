"""Check and deploy only the private trial of the existing three Workers."""
import argparse
import hashlib
import json
import os
from pathlib import Path
from contextlib import contextmanager
import re
import secrets
import shutil
import subprocess
import tempfile
import time
from urllib.error import HTTPError, URLError
from urllib.request import build_opener, HTTPRedirectHandler, Request

from verify import base, verify_output

# The normal account build stops reservations. The initial relay has no ingress.
builds = {
    "publication": ("publication", "staging"),
    "closed": ("accounts", "staging"),
    "relay": ("relay", "staging"),
    "bootstrap": ("relay", "staging-bootstrap"),
    "trial": ("accounts", "staging-trial"),
}
names = {service: f"formola-{service}-staging" for service, _ in builds.values()}
cf = base / "accounts/node_modules/.bin/cf"
# SHA-256 of the one Cloudflare account ID the owner approved for this trial. It also
# runs unrelated Workers. Changing accounts needs a reviewed commit, not a new secret.
approved_account = "47b7dbc072e09502b71570616b2f09ceb03d8cbdb3e0b9b5de2a07cc8a567239"


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def origins(label):
    require(re.fullmatch(r"(?!xn--)[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?", label),
            "Expected a single workers.dev account label")
    return tuple(f"https://{names[name]}.{label}.workers.dev" for name in ("accounts", "relay"))


def credentials(accounts):
    ids = os.environ.get("STAGING_TESTER_IDS", "").split(",")
    require(1 <= len(ids) <= 8 and len(set(ids)) == len(ids) and
            all(re.fullmatch("[1-9][0-9]{0,15}", value) and int(value) < 2 ** 53 for value in ids),
            "Expected one to eight distinct numeric GitHub tester IDs")
    client, secret = (os.environ.get("STAGING_CLIENT_" + key, "") for key in ("ID", "SECRET"))
    require(all(re.fullmatch("[A-Za-z0-9._-]{12,256}", value) for value in (client, secret))
            and client != secret, "Missing or invalid dedicated OAuth application")
    return {"TESTER_IDS": ",".join(ids), "CLIENT_ID": client, "CLIENT_SECRET": secret,
            "CALLBACK": accounts + "/v1/callback", "APP_ORIGIN": accounts}


class Direct(HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def request(url, *, token=None, payload=None, headers=None, expected=200):
    fields = {"Accept-Encoding": "identity", "User-Agent": "Formola staging check"}
    if token:
        fields["Authorization"] = "Bearer " + token
    if isinstance(payload, dict):
        fields["Content-Type"] = "application/json"
        payload = json.dumps(payload).encode()
    elif payload is not None:
        fields["Content-Type"] = "application/octet-stream"
    req = Request(url, data=payload, headers=fields | (headers or {}))
    try:
        reply = build_opener(Direct).open(req, timeout=15)
    except HTTPError as error:
        reply = error
    with reply:
        require(reply.status == expected, f"Unexpected HTTP {reply.status} on {req.selector.split('?')[0].split('/')[-1]}")
        limit = 262144 if token else 16384
        data = reply.read(limit + 1)
        require(len(data) <= limit, "Response exceeded limit")
        if not token:
            require("no-store" in reply.headers.get("Cache-Control", "").lower(), "Cacheable response")
        if isinstance(payload, bytes) and expected == 200 and fields["Content-Type"] == "application/octet-stream":
            require(int.from_bytes(data[:4], "big") == len(data) - 4, "Invalid relay response")
            data = data[4:]
        return json.loads(data)


def probe(label, *, closed=None):
    accounts, relay = origins(label)
    capacity = request(accounts + "/v1/capacity", payload={})
    require(set(capacity) == {"available"} and type(capacity["available"]) is bool,
            "Invalid capacity response")
    # A full directory is healthy. Keep updates and recovery available to existing testers.
    if closed is not None:
        require(capacity["available"] is not closed, "Unexpected admission state")
    print("New reservations available" if capacity["available"] else "New reservations paused or full")
    require(request(accounts + "/v1/web", payload={}, expected=403).get("error") == "denied",
            "Browser enrollment is not closed")
    caps = request(relay + "/v1/capabilities", payload=b"")
    require(caps.get("auth") == "session" and caps.get("v") == 1 and
            {"activate", "append", "read", "recovery"} <= set(caps["operations"]),
            "Unexpected relay protocol")
    # A nonexistent session exercises the live relay → Gate → Directory path.
    # It must be refused before opening a workspace object.
    head = json.dumps({"handle": "0" * 64}).encode()
    reply = request(relay + "/v1/head", payload=len(head).to_bytes(4, "big") + head,
                    headers={"X-Formola-Session": "0" * 64, "Authorization": "Bearer " + "0" * 64},
                    expected=401)
    require(reply.get("error") == "session", "Unexpected account gate response")
    print("Verified capacity, closed web enrollment, hosted relay and session refusal")


def check_device_flow(accounts):
    # Never reveal the code, approve a sign-in, or create an account in CI.
    proof = secrets.token_bytes(32)
    result = request(accounts + "/v1/device", payload={"initiator": hashlib.sha256(proof).hexdigest()})
    require(result["url"] == "https://github.com/login/device" and result["code"],
            "GitHub device sign-in unavailable")
    cancelled = request(accounts + "/v1/cancel", payload={"transaction": result["transaction"]},
                        headers={"X-Formola-Initiator": proof.hex()})
    require(cancelled == {"canceled": True}, "Could not cancel test sign-in")
    print("GitHub device flow started and cancelled before consent")


def invoke(folder, mode, project_secrets, access=None):
    # Only the reviewed cf executable receives the deployment credentials.
    # Run outside the checkout with just a copy of the verified build output.
    with tempfile.TemporaryDirectory() as scratch:
        root = Path(scratch)
        shutil.copytree(folder, root / ".cloudflare/output/v1")
        env = {"HOME": scratch, "PATH": os.environ["PATH"], "CI": "true", "CF_SEND_TELEMETRY": "false"}
        cmd = [cf, "deploy", "--mode", mode, "--prebuilt", "--no-provision",
               "--durable-objects-code-update-mode", "immediate"]
        if project_secrets:
            file = root / "runtime.json"
            with os.fdopen(os.open(file, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as stream:
                json.dump(project_secrets, stream)
            cmd.extend(["--secrets-file", file])
        if access is None:
            cmd.append("--dry-run")
        else:
            env.update(access)
        # Treat subprocess diagnostics and local logs as confidential.
        result = subprocess.run(cmd, env=env, cwd=root, stdin=subprocess.DEVNULL,
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=180)
        require(result.returncode == 0, f"cf deploy failed on {folder.name}, status {result.returncode}")


def fingerprint(directory):
    digest = hashlib.sha256()
    for name, (service, mode) in builds.items():
        checksum = verify_output(service, directory / name, mode)
        digest.update(f"{name} {checksum}\n".encode())
    # The alternate upload modes may change bindings, never application code.
    def code(name):
        folder = directory / name / "workers/default/bundle"
        return {p.relative_to(folder): hashlib.sha256(p.read_bytes()).digest()
                for p in folder.rglob("*") if p.is_file()}
    for mode, tested in [("trial", "closed"), ("bootstrap", "relay")]:
        require(code(mode) == code(tested) and code(tested), "Deployment code differs from tested Worker")
    return digest.hexdigest()


@contextmanager
def output(project, mode):
    build = project / ".cloudflare/output"
    if mode == "staging":
        yield build
        return
    # Keep the tested defaults intact, including on build or verification failure.
    with tempfile.TemporaryDirectory(dir=build.parent) as tmp:
        original = Path(tmp) / "original"
        build.rename(original)
        try:
            subprocess.run([project / "node_modules/.bin/cf", "build", "--mode", mode], cwd=project, check=True)
            yield build
        finally:
            if build.exists():
                build.rename(Path(tmp) / "variant")
            original.rename(build)


def prepare(directory):
    require(not any(os.environ.get(key) for key in ("CLOUDFLARE_API_TOKEN", "STAGING_CLIENT_SECRET",
                                                     "STAGING_TESTER_IDS")), "Use a credential-free builder")
    directory.mkdir(parents=True, exist_ok=False)
    for name, (service, mode) in builds.items():
        project = base / service
        target = directory / name
        with output(project, mode) as build:
            shutil.copytree(build / "v1", target)
        verify_output(service, target, mode)
        config = json.loads((target / "workers/default/worker.config.json").read_text())
        dummy = {key: "synthetic-only" for key, entry in config["env"].items() if entry["type"] == "secret"}
        invoke(target, mode, dummy)
        print("Verified prebuilt dry run", name, flush=True)
    checksum = fingerprint(directory)
    print("Verified staging build set", checksum)
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a") as out:
            print("checksum=" + checksum, file=out)



def inventory(read, label):
    require(read("subdomain")["subdomain"] == label, "Workers account has a different subdomain")
    scripts = {s["id"] for s in read("scripts")}
    # The account is shared. Never read or change a Worker outside the three trial names.
    scripts &= set(names.values())
    for script in scripts:
        config = read(f"scripts/{script}/settings")
        require(any(b.get("name") == "TRIAL" and b.get("type") == "plain_text"
                    and b.get("text") == "formola-private-v1" for b in config["bindings"]),
                "Refusing to replace an unrecognized Worker")
        require(not config.get("tail_consumers") and not config.get("logpush"),
                "Review existing log export before deploying")
    return scripts


def deploy(directory, action):
    require(os.environ.get("GITHUB_REPOSITORY") == "Formo-la/Formola" and
            os.environ.get("GITHUB_REF") == "refs/heads/main" and
            os.environ.get("GITHUB_EVENT_NAME") == "workflow_dispatch" and
            os.environ.get("APPROVED_ACCOUNT") == "true", "Deployment gate is closed")
    require(action in ("deploy", "pause"), "Unknown operation")
    require(fingerprint(directory) == os.environ["EXPECTED_BUILD"], "Unverified build output")
    label = os.environ["STAGING_SUBDOMAIN"]
    accounts, _ = origins(label)
    settings = credentials(accounts)
    access = {key: os.environ[key] for key in ("CLOUDFLARE_ACCOUNT_ID", "CLOUDFLARE_API_TOKEN")}
    account, token = access.values()
    require(re.fullmatch("[a-f0-9]{32}", account) and token and token.strip() == token,
            "Missing or invalid Cloudflare configuration")
    require(hashlib.sha256(account.encode()).hexdigest() == approved_account,
            "Not the Cloudflare account approved for this trial")

    def read(path):
        data = request(f"https://api.cloudflare.com/client/v4/accounts/{account}/workers/{path}", token=token)
        require(data["success"] is True, "Cloudflare settings unavailable")
        return data["result"]

    existing = inventory(read, label)

    def publish(name):
        service, mode = builds[name]
        # No public publishing or recovery of operator privileges. There is no
        # corresponding operator bearer in this installation.
        values = {"accounts": settings, "publication": {"OPERATOR_DIGEST": secrets.token_hex(32)}}
        print("Applying verified staging output", name, flush=True)
        invoke(directory / name, mode, values.get(service, {}), access)
        route = read(f"scripts/{names[service]}/subdomain")
        require(route["enabled"] is (name not in ("bootstrap", "publication"))
                and route["previews_enabled"] is False, "Unexpected Worker routes")

    if action == "pause":
        require(set(names.values()) == existing, "No complete staging deployment to pause")
        publish("closed")
    else:
        # On an update, apply the tester changes and stop reservations first.
        # On an empty account only, break the service binding cycle with the
        # same relay and namespace, without any publicly reachable entry point.
        if names["accounts"] in existing:
            require(set(names.values()) == existing, "Incomplete bindings on a previously active account")
            publish("closed")
        if names["relay"] not in existing:
            publish("bootstrap")
        publish("publication")
        if names["accounts"] not in existing:
            publish("closed")
        publish("relay")
    require(inventory(read, label) == set(names.values()), "Missing private Worker")
    wait_for_service(label, closed=True)
    if action == "deploy":
        check_device_flow(accounts)
        try:
            publish("trial")
            settings_live = read(f"scripts/{names['accounts']}/settings")
            flags = {b["name"]: b.get("text") for b in settings_live["bindings"]
                     if b.get("type") == "plain_text"}
            require(flags.get("ADMISSION") == "open" and flags.get("PILOT_SLOTS") == "4"
                    and flags.get("LOGIN_MODE") == "private-device", "Unverified tester policy")
            wait_for_service(label, closed=None if names["accounts"] in existing else False)
        except Exception:
            print("Could not confirm admission. Closing new reservations.", flush=True)
            publish("closed")
            raise


def wait_for_service(label, *, closed):
    for delay in (0, 4, 10, 20):
        time.sleep(delay)
        try:
            return probe(label, closed=closed)
        except (URLError, TimeoutError, RuntimeError):
            if delay == 20:
                raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("prepare", "probe", "deploy", "pause"))
    parser.add_argument("target", help="workers.dev label for probe, build directory otherwise")
    args = parser.parse_args()
    if args.action == "probe":
        probe(args.target)
    elif args.action == "prepare":
        prepare(Path(args.target).resolve())
    else:
        deploy(Path(args.target).resolve(), args.action)


if __name__ == "__main__":
    try:
        main()
    except RuntimeError as error:
        raise SystemExit(str(error)) from None
    except Exception as error:
        # Do not print provider replies, paths, application secrets or account IDs.
        raise SystemExit(f"Staging stopped ({type(error).__name__}). Check configuration and provider status.") from None
