#!/usr/bin/env python3
"""Create and sign release metadata; the private signing key never enters artifacts.
Tạo và ký metadata release; private key không đi vào artifact.
"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def main():
    """Package exact built executables and embed the public trust anchor in the installer.
    Đóng gói executable đã build và nhúng public trust anchor vào installer.
    """
    version = subprocess.check_output(["target/release/forgerust", "--version"], text=True).strip().split()[-1]
    if os.environ["GITHUB_REF_NAME"] != "v" + version:
        raise ValueError("Tag/Cargo version mismatch")
    public = os.environ["FORGERUST_RELEASE_PUBLIC_KEY"].strip() + "\n"
    private = os.environ["FORGERUST_RELEASE_SIGNING_KEY"]
    output = Path("dist")
    output.mkdir(exist_ok=False)
    files = []
    for name in ("forgerust", "forgerust-server"):
        source = Path("target/release") / name
        data = source.read_bytes()
        files.append({"name": name, "bytes": len(data), "sha256": "sha256:" + hashlib.sha256(data).hexdigest()})
        shutil.copy2(source, output / (name + "-linux-x86_64"))
    schema = subprocess.check_output(["target/release/forgerust", "distribution-schema"], text=True).strip()
    manifest = {"schema_version": 1, "version": version, "target": "x86_64-unknown-linux-gnu", "commit": os.environ["GITHUB_SHA"], "schema_sha256": schema, "files": files}
    path = output / "manifest.json"
    path.write_text(json.dumps(manifest, separators=(",", ":")) + "\n")
    with tempfile.TemporaryDirectory() as temporary:
        key = Path(temporary) / "signing.pem"
        key.write_text(private)
        key.chmod(0o600)
        derived = subprocess.check_output(["openssl", "pkey", "-in", str(key), "-pubout"], text=True)
        der = subprocess.check_output(["openssl", "pkey", "-in", str(key), "-pubout", "-outform", "DER"])
        if len(der) != 44 or not der.startswith(bytes.fromhex("302a300506032b6570032100")):
            raise ValueError("Release signing key must be Ed25519")
        if derived.strip() != public.strip():
            raise ValueError("Release signing key does not match pinned public key")
        subprocess.run(["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", str(key), "-in", str(path), "-out", str(output / "manifest.sig")], check=True)
    shutil.copy2("installer/target/release/forgerust-installer", output / "forgerust-installer-linux-x86_64")
    with tempfile.TemporaryDirectory() as temporary:
        key = Path(temporary) / "public.pem"
        key.write_text(public)
        subprocess.run(["openssl", "pkeyutl", "-verify", "-pubin", "-rawin", "-inkey", str(key), "-in", str(path), "-sigfile", str(output / "manifest.sig")], check=True)


if __name__ == "__main__":
    main()
