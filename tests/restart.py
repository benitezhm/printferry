"""Loopback demo smoke test for generated credentials and process restart."""
import os
import pty
import re
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request
from pathlib import Path

binary = sys.argv[1]
url = "http://127.0.0.1:8787"
with tempfile.TemporaryDirectory() as folder:
    hashes = Path(folder) / "hashes.toml"
    read, write = pty.openpty()
    subprocess.run([binary, "init", hashes], stdout=write, check=True)
    data = os.read(read, 4096)
    os.close(write)
    os.close(read)
    token = re.search(rb"API token: (\w+)", data)[1].decode()
    password = re.search(rb"Operator password: (\w+)", data)[1]
    assert hashes.stat().st_mode & 0o777 == 0o600
    assert password not in hashes.read_bytes()
    assert token.encode() in hashes.read_bytes()
    show = subprocess.run([binary, "show-token", hashes], capture_output=True, text=True, check=True)
    assert show.stdout.strip() == token
    cookie = None
    for _ in range(2):
        app = subprocess.Popen([binary, "--demo", hashes], stdout=subprocess.PIPE)
        try:
            assert url.encode() in app.stdout.readline()
            assert urllib.request.urlopen(url + "/readyz", timeout=5).status == 200
            api = urllib.request.Request(url + "/api/v1/printers", headers={"Authorization": "Bearer " + token})
            assert urllib.request.urlopen(api, timeout=5).status == 200
            if cookie:
                try:
                    urllib.request.urlopen(urllib.request.Request(url + "/ui/jobs", headers={"Cookie": cookie}), timeout=5)
                    raise AssertionError("Session survived restart")
                except urllib.error.HTTPError as error:
                    assert error.code == 401
            login = urllib.request.Request(url + "/ui/login", data=password,
                headers={"Origin": url, "X-CSRF-Token": "login", "Content-Type": "text/plain"})
            cookie = urllib.request.urlopen(login, timeout=5).headers["Set-Cookie"].split(";")[0]
        finally:
            app.terminate()
            app.wait(timeout=5)
print("Credential and restart test passed")
