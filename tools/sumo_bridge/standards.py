"""Standards evaluation for the bridge.

The rule engine lives in Rust (`crates/standards_adapter`), so the bridge runs
its `standards-eval` binary as a subprocess and passes the JSON report through
unchanged. The report is a contract of its own: ``schemaVersion`` 1, headline
counts, and per-rule results with citation, source document and inputs.

The binary path comes from ``--standards-bin`` or ``$STANDARDS_EVAL_BIN``. When
it is missing the bridge says so with a code the browser can show, instead of
silently reporting zero results.
"""
import json
import os
import subprocess

#: Report contract this bridge forwards; newer reports are refused.
REPORT_SCHEMA_VERSION = 1

DEFAULT_TIMEOUT_S = 30.0


class StandardsError(Exception):
    """A standards evaluation that could not produce a report."""

    def __init__(self, code, message):
        super().__init__(message)
        self.code = code
        self.message = message


def find_binary(explicit=None):
    """The evaluator command, or None when nothing is configured."""
    return explicit or os.environ.get("STANDARDS_EVAL_BIN")


def _command(binary):
    """Accept a path or an argv prefix (tests pass ``[python, script]``)."""
    if isinstance(binary, (list, tuple)):
        return list(binary)
    return [binary]


def evaluate(scenario_document, binary, timeout=DEFAULT_TIMEOUT_S):
    """Evaluate one scenario document and return the parsed report."""
    if not binary:
        raise StandardsError(
            "standards_unavailable",
            "no standards evaluator configured; pass --standards-bin "
            "(or set STANDARDS_EVAL_BIN) to the standards-eval binary")
    if not isinstance(scenario_document, dict):
        raise StandardsError("invalid_scenario", "scenario must be a JSON object")

    command = _command(binary) + ["--scenario", "-"]
    try:
        completed = subprocess.run(
            command,
            input=json.dumps(scenario_document),
            capture_output=True,
            text=True,
            timeout=timeout,
        )
    except OSError as error:
        raise StandardsError(
            "standards_unavailable",
            "cannot run the standards evaluator: %s" % (error,)) from error
    except subprocess.TimeoutExpired as error:
        raise StandardsError(
            "standards_timeout",
            "standards evaluation took longer than %.0f s" % timeout) from error

    try:
        payload = json.loads(completed.stdout or "")
    except ValueError as error:
        detail = (completed.stderr or "").strip().splitlines()
        raise StandardsError(
            "standards_failed",
            "standards evaluator wrote no JSON report%s"
            % (": " + detail[-1] if detail else "")) from error

    if not isinstance(payload, dict):
        raise StandardsError("standards_failed", "standards report is not a JSON object")
    error = payload.get("error")
    if isinstance(error, dict):
        raise StandardsError(
            str(error.get("code") or "standards_failed"),
            str(error.get("message") or "standards evaluation failed"))
    if completed.returncode != 0:
        raise StandardsError(
            "standards_failed",
            "standards evaluator exited with status %d" % completed.returncode)

    version = payload.get("schemaVersion")
    if version != REPORT_SCHEMA_VERSION:
        raise StandardsError(
            "unsupported_schema_version",
            "standards report schemaVersion %r is not supported (this bridge "
            "understands %d)" % (version, REPORT_SCHEMA_VERSION))
    return payload
