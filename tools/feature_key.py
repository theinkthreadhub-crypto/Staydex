"""Make a HoReCa One FEATURE key for one client PC (vendor only).

Uses the same private key file as HoReCa One licence keys (setu-license-private.pem, never share it).

    python feature_key.py --install HRC1A2B3C4D5E6F7 --pem setu-license-private.pem whatsapp inventory online

Features: whatsapp qr tokens inventory online bookings staff outlets accounts  (or: all)
The client enters the key in Settings > Plan & features. Features not listed are switched off.
"""
import argparse, base64, datetime, hashlib, secrets
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.hazmat.primitives.asymmetric.utils import decode_dss_signature

FEATURES = ['whatsapp', 'qr', 'tokens', 'inventory', 'online', 'bookings', 'staff', 'outlets', 'accounts']
EPOCH = datetime.date(2026, 1, 1)

def main():
    a = argparse.ArgumentParser()
    a.add_argument('--install', required=True, help='Install ID shown in Settings > Plan & features')
    a.add_argument('--pem', required=True)
    a.add_argument('features', nargs='+')
    o = a.parse_args()
    names = FEATURES if o.features == ['all'] else o.features
    bad = [f for f in names if f not in FEATURES]
    if bad:
        raise SystemExit(f'Unknown feature: {bad}. Use: {FEATURES}')
    mask = sum(1 << FEATURES.index(f) for f in names)
    clean = ''.join(c for c in o.install.upper() if c.isalnum())
    ih = hashlib.sha256(clean.encode()).digest()[:4]
    issued = (datetime.date.today() - EPOCH).days
    payload = bytes([1, 8]) + mask.to_bytes(2, 'big') + ih + secrets.token_bytes(3) + issued.to_bytes(2, 'big')
    key = serialization.load_pem_private_key(open(o.pem, 'rb').read(), password=None)
    r, s = decode_dss_signature(key.sign(payload, ec.ECDSA(hashes.SHA256())))
    raw = payload + r.to_bytes(32, 'big') + s.to_bytes(32, 'big')
    text = 'SETU' + base64.b32encode(raw).decode().rstrip('=')
    print('-'.join(text[i:i + 8] for i in range(0, len(text), 8)))
    print('Features ON:', ', '.join(names))

if __name__ == '__main__':
    main()
