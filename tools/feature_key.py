"""Make a HoReCa One PLAN key for one client business (vendor only). Normally made in Super Admin → hotel →
Features & type (it reaches the shop PC by itself); this tool is the offline way.

Uses the same private key file as HoReCa One licence keys (setu-license-private.pem, never share it).

    python feature_key.py --business 9876543210 --type restaurant --pem setu-license-private.pem whatsapp inventory online

Features: whatsapp qr tokens inventory online bookings staff outlets accounts banquet loyalty kitchen tally phone agents
(or: all, or: basic for none). --type: retail | restaurant | hotel (the client cannot change it).
Business ID = the owner's mobile number (Settings > Plan & features shows it). The key works on any PC of
that business, and the features also come back with a backup restore. Features not listed are switched off.
"""
import argparse, base64, datetime, hashlib, secrets
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.hazmat.primitives.asymmetric.utils import decode_dss_signature

FEATURES = ['whatsapp', 'qr', 'tokens', 'inventory', 'online', 'bookings', 'staff', 'outlets', 'accounts',
            'banquet', 'loyalty', 'kitchen', 'tally', 'phone', 'agents']  # order = licence.rs; never reorder
EDITIONS = ['', 'retail', 'restaurant', 'hotel']
EPOCH = datetime.date(2026, 1, 1)

def main():
    a = argparse.ArgumentParser()
    a.add_argument('--business', required=True, help="Owner's 10-digit mobile (Business ID in Settings > Plan & features)")
    a.add_argument('--type', required=True, choices=EDITIONS[1:], help='business type')
    a.add_argument('--pem', required=True)
    a.add_argument('features', nargs='+')
    o = a.parse_args()
    names = FEATURES if o.features == ['all'] else [] if o.features == ['basic'] else o.features
    bad = [f for f in names if f not in FEATURES]
    if bad:
        raise SystemExit(f'Unknown feature: {bad}. Use: {FEATURES}')
    mask = sum(1 << FEATURES.index(f) for f in names)
    clean = ''.join(c for c in o.business if c.isdigit())[-10:]
    if len(clean) != 10:
        raise SystemExit('Business ID must be the 10-digit owner mobile number')
    ih = hashlib.sha256(clean.encode()).digest()[:4]
    issued = (datetime.date.today() - EPOCH).days
    payload = bytes([1, 9]) + mask.to_bytes(2, 'big') + ih + bytes([EDITIONS.index(o.type)]) + secrets.token_bytes(2) + issued.to_bytes(2, 'big')
    key = serialization.load_pem_private_key(open(o.pem, 'rb').read(), password=None)
    r, s = decode_dss_signature(key.sign(payload, ec.ECDSA(hashes.SHA256())))
    raw = payload + r.to_bytes(32, 'big') + s.to_bytes(32, 'big')
    text = 'SETU' + base64.b32encode(raw).decode().rstrip('=')
    print('-'.join(text[i:i + 8] for i in range(0, len(text), 8)))
    print('Business type:', o.type, '· Features ON:', ', '.join(names) or 'basic only')

if __name__ == '__main__':
    main()
