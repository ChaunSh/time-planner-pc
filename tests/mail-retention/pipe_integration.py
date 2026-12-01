"""Run after building the mail service. Uses only a temporary LOCALAPPDATA."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time
import uuid

root = Path(__file__).resolve().parents[2]
service = Path(sys.argv[1]) if len(sys.argv) > 1 else root / "windows-mail-service/bin/Debug/net10.0/CoursePlanner.MailService.dll"
pipe = "courseplanner-test-" + uuid.uuid4().hex
pipe_path = "\\\\.\\pipe\\" + pipe

with tempfile.TemporaryDirectory(prefix="courseplanner-mail-test-") as directory:
    env = os.environ.copy()
    env["LOCALAPPDATA"] = directory
    command = (["dotnet", str(service)] if service.suffix.lower() == ".dll" else [str(service)]) + ["--pipe", pipe]
    options = dict(env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                   creationflags=subprocess.CREATE_NO_WINDOW)
    process = subprocess.Popen(command, **options)
    try:
        def connect():
            for _ in range(200):
                try:
                    return open(pipe_path, "r+b", buffering=0)
                except OSError:
                    if process.poll() is not None:
                        raise RuntimeError("service exited before connection")
                    time.sleep(0.025)
            raise TimeoutError("service pipe unavailable")

        def call(method, parameters=None):
            with connect() as client:
                request = {"id": "test", "method": method, "params": parameters or {}}
                client.write((json.dumps(request) + "\n").encode())
                response = json.loads(client.readline())
                if not response["ok"]:
                    raise RuntimeError(response.get("error"))
                return response["result"]

        idle = connect()
        duplicate = subprocess.Popen(command, **options)
        assert duplicate.wait(timeout=10) == 0
        assert call("health")["pipeName"] == pipe
        assert call("health")["pipeName"] == pipe  # reconnect to surviving service
        assert call("clear_cache")["deletedEmails"] == 0
        for _ in range(10):
            errors = []
            def safe_call(method):
                try:
                    call(method)
                except Exception as error:
                    errors.append(error)
            threads = [threading.Thread(target=safe_call, args=(method,))
                       for method in ("clear_cache", "sign_out", "auth_status")]
            for thread in threads: thread.start()
            for thread in threads: thread.join(timeout=10)
            assert not any(thread.is_alive() for thread in threads), "concurrent mail operations hung"
            assert not errors, errors
            assert not call("auth_status")["authenticated"]
        for i in range(25):
            errors = []
            def update(method, params):
                try:
                    call(method, params)
                except Exception as error:
                    errors.append(error)
            a = threading.Thread(target=update, args=("set_retention", {"emailRetentionDays": 31 + i}))
            b = threading.Thread(target=update, args=("set_sync_interval", {"intervalMinutes": 20 + i}))
            a.start(); b.start(); a.join(); b.join()
            assert not errors, errors
            settings = call("get_config")
            assert settings["emailRetentionDays"] == 31 + i
            assert settings["syncIntervalMinutes"] == 20 + i
        assert call("shutdown")["stopped"]
        assert process.wait(timeout=10) == 0  # idle client's read is cancelled
        idle.close()
        print("Single-instance, reconnect, concurrent settings and shutdown checks passed")
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
