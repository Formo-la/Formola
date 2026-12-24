"""Exercise the deployment guardrails offline. No provider or tester credentials."""
import hashlib
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import staging as trial


@unittest.skipUnless(os.getenv("TEST_RESTRICTED_TRIAL") == "1", "requires the restricted Worker harness")
class WorkerProbe(unittest.TestCase):
    def test_live_protocol_shape(self):
        accounts, relay = os.environ["TEST_ACCOUNTS"], os.environ["TEST_RELAY"]
        for origin in (accounts, relay):
            self.assertRegex(origin, "^http://127[.]0[.]0[.]1:[0-9]+$")
        with patch.object(trial, "origins", return_value=(accounts, relay)):
            trial.probe("test-only")
            trial.check_device_flow(accounts)


class Staging(unittest.TestCase):
    def setUp(self):
        clean = patch.dict(os.environ, {
            "GITHUB_REPOSITORY": "Formo-la/Formola", "GITHUB_REF": "refs/heads/main",
            "GITHUB_EVENT_NAME": "workflow_dispatch", "APPROVED_ACCOUNT": "true",
            "EXPECTED_BUILD": "checked", "STAGING_SUBDOMAIN": "test-only",
            "STAGING_CLIENT_ID": "synthetic-client", "STAGING_CLIENT_SECRET": "synthetic-never-log",
            "STAGING_TESTER_IDS": "100,200", "CLOUDFLARE_ACCOUNT_ID": "0" * 32,
            "CLOUDFLARE_API_TOKEN": "synthetic-only", "PATH": os.environ["PATH"],
        }, clear=True)
        clean.start()
        self.addCleanup(clean.stop)
        account = patch.object(trial, "approved_account", hashlib.sha256(b"0" * 32).hexdigest())
        account.start()
        self.addCleanup(account.stop)

    def test_rejects_ambiguous_or_untrusted_configuration(self):
        for name in ["", "-wrong", "a.b", "a/b", "a:b", "a\n", "xn--a", "a" * 64]:
            with self.assertRaises(RuntimeError):
                trial.origins(name)
        for ids in ["", "0", "01", "12,", "user", "12,12", "1, 2", "9007199254740992", "1,2,3,4,5,6,7,8,9"]:
            os.environ["STAGING_TESTER_IDS"] = ids
            with self.assertRaises(RuntimeError):
                trial.credentials("https://accounts.invalid")

    def test_preflight_before_any_change(self):
        with patch.object(trial, "request") as network, patch.object(trial, "fingerprint", return_value="checked"):
            for key in ["GITHUB_REF", "GITHUB_EVENT_NAME", "GITHUB_REPOSITORY", "APPROVED_ACCOUNT",
                        "EXPECTED_BUILD", "STAGING_SUBDOMAIN", "STAGING_TESTER_IDS", "STAGING_CLIENT_SECRET",
                        "CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID"]:
                with patch.dict(os.environ, {key: ""}), self.assertRaises(RuntimeError):
                    trial.deploy(Path("."), "deploy")
            with patch.dict(os.environ, {"CLOUDFLARE_ACCOUNT_ID": "1" * 32}), \
                    self.assertRaisesRegex(RuntimeError, "Not the Cloudflare account"):
                trial.deploy(Path("."), "deploy")
            network.assert_not_called()

    def test_leaves_unrelated_scripts_alone(self):
        relay = trial.names["relay"]
        marked = {"bindings": [{"name": "TRIAL", "type": "plain_text", "text": "formola-private-v1"}]}
        # Reading anything about an unrelated Worker would raise KeyError.
        manifest = {"subdomain": {"subdomain": "test-only"}, f"scripts/{relay}/settings": marked,
                    "scripts": [{"id": name} for name in ("unrelated", "formola", relay + "-2", relay)]}
        self.assertEqual(trial.inventory(manifest.__getitem__, "test-only"), {relay})
        with self.assertRaisesRegex(RuntimeError, "different subdomain"):
            trial.inventory(manifest.__getitem__, "wrong")
        # A Worker that has a trial name but not the trial marker is not ours to replace.
        manifest[f"scripts/{relay}/settings"] = {"bindings": []}
        with self.assertRaisesRegex(RuntimeError, "unrecognized Worker"):
            trial.inventory(manifest.__getitem__, "test-only")

    @patch("builtins.print")
    def test_cycle_and_failure_recovery(self, _log):
        all_names = set(trial.names.values())
        for existing, action, sequence in [
            (all_names, "uncertain", ["closed", "publication", "relay", "trial"]),
            (set(), "deploy", ["bootstrap", "publication", "closed", "relay", "trial"]),
            ({trial.names["relay"]}, "deploy", ["publication", "closed", "relay", "trial"]),
            (all_names, "deploy", ["closed", "publication", "relay", "trial"]),
            (all_names, "pause", ["closed"]),
        ]:
            done = []
            def execute(folder, mode, values, access):
                done.append(folder.name)
                if action == "uncertain" and folder.name == "trial":
                    raise TimeoutError("uncertain publication")
                self.assertEqual(set(access), {"CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID"})
                self.assertEqual("CLIENT_SECRET" in values, folder.name in ("closed", "trial"))
                self.assertEqual("OPERATOR_DIGEST" in values, folder.name == "publication")
            def route(url, **kwargs):
                if url.endswith("/settings"):
                    flags = {"ADMISSION": "open", "PILOT_SLOTS": "4", "LOGIN_MODE": "private-device"}
                    return {"success": True, "result": {"bindings": [
                        {"name": name, "type": "plain_text", "text": value} for name, value in flags.items()]}}
                return {"success": True, "result": {"enabled": done[-1] not in ("publication", "bootstrap"),
                                                    "previews_enabled": False}}
            with (patch.object(trial, "request", side_effect=route),
                  patch.object(trial, "fingerprint", return_value="checked"),
                  patch.object(trial, "inventory", side_effect=[existing, all_names]),
                  patch.object(trial, "invoke", side_effect=execute),
                  patch.object(trial, "wait_for_service", side_effect=[None, RuntimeError("down")]),
                  patch.object(trial, "check_device_flow") as device):
                if action == "uncertain":
                    with self.assertRaises(TimeoutError):
                        trial.deploy(Path("."), "deploy")
                    self.assertEqual(done, [*sequence, "closed"])
                elif action == "pause":
                    trial.deploy(Path("."), action)
                    device.assert_not_called()
                    self.assertEqual(done, sequence)
                else:
                    with self.assertRaisesRegex(RuntimeError, "down"):
                        trial.deploy(Path("."), action)
                    device.assert_called_once()
                    self.assertEqual(done, [*sequence, "closed"])

    def test_private_runtime_file_and_process(self):
        paths = []
        def run(cmd, **opts):
            secret = Path(cmd[cmd.index("--secrets-file") + 1])
            paths.append(secret)
            self.assertEqual(secret.stat().st_mode & 0o777, 0o600)
            self.assertEqual(json.loads(secret.read_text())["CLIENT_SECRET"], "synthetic-never-log")
            self.assertNotIn("synthetic-never-log", str(cmd) + str(opts))
            self.assertNotIn("--force", cmd)
            self.assertIn("--no-provision", cmd)
            self.assertEqual(opts["env"]["CF_SEND_TELEMETRY"], "false")
            raise TimeoutError()
        with tempfile.TemporaryDirectory() as root, patch.object(trial.subprocess, "run", side_effect=run):
            with self.assertRaises(TimeoutError):
                trial.invoke(Path(root), "staging", trial.credentials("https://accounts.invalid"))
        self.assertFalse(paths[0].exists())


if __name__ == "__main__":
    unittest.main()
