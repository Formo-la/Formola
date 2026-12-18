"""Ephemeral PKI for isolated TLS tests. Use only in a new private directory."""
import datetime as dt
import os
from pathlib import Path

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization as enc
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.x509.oid import ExtendedKeyUsageOID as Usage


def name(label):
    return x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, label)])


def write(path, payload):
    with Path(path).open("xb") as out:
        out.write(payload)


def certificate(label, serial, role=None):
    key = ec.generate_private_key(ec.SECP256R1())
    subject = name(label + ".invalid")
    builder = (x509.CertificateBuilder()
               .subject_name(subject)
               .issuer_name(name("root.invalid"))
               .serial_number(serial)
               .not_valid_before(now - day)
               .not_valid_after(now + day)
               .public_key(key.public_key())
               .add_extension(x509.BasicConstraints(ca=role is None, path_length=None), True)
               .add_extension(x509.KeyUsage(True, False, False, False, False,
                                             role is None, role is None, False, False), True))
    if role:
        builder = (builder.add_extension(x509.ExtendedKeyUsage([role]), False)
                   .add_extension(x509.SubjectAlternativeName([x509.DNSName(label + ".invalid")]), False))
        write(label + ".pk8", key.private_bytes(enc.Encoding.DER, enc.PrivateFormat.PKCS8,
                                               enc.NoEncryption()))
    cert = builder.sign(issuer if role else key, hashes.SHA256())
    write(label + ".der", cert.public_bytes(enc.Encoding.DER))
    return key


if __name__ == "__main__":
    os.umask(0o077)
    now = dt.datetime.now(dt.timezone.utc)
    day = dt.timedelta(days=1)
    issuer = certificate("root", 1)
    certificate("device", 2, Usage.SERVER_AUTH)
    certificate("agent", 3, Usage.CLIENT_AUTH)
    certificate("substitute", 4, Usage.CLIENT_AUTH)
    for label in ("valid", "expired", "revoked"):
        builder = (x509.CertificateRevocationListBuilder()
                   .issuer_name(name("root.invalid"))
                   .last_update(now - 2 * day)
                   .next_update(now - day if label == "expired" else now + day)
                   .add_extension(x509.CRLNumber(1), False))
        if label == "revoked":
            revoked = (x509.RevokedCertificateBuilder()
                       .serial_number(3)
                       .revocation_date(now - day).build())
            builder = builder.add_revoked_certificate(revoked)
        write(label + ".crl", builder.sign(issuer, hashes.SHA256()).public_bytes(enc.Encoding.DER))
