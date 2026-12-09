#!/usr/bin/env bash
# Issue a service's internal-RPC leaf from the development CA: its one URI SAN
# is the service's identity, spiffe://macro.com/local/<service>, and it serves
# and calls (serverAuth and clientAuth).
set -euo pipefail
certs_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
output_dir="${1:?output directory required}"
service="${2:?service name required}"
if [[ ! "$service" =~ ^[a-z][a-z-]*$ ]]; then
  echo "Invalid service name: $service" >&2
  exit 1
fi
mkdir -p "$output_dir"
openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 \
  -out "$output_dir/private-key.pem"
openssl req -new -key "$output_dir/private-key.pem" \
  -out "$output_dir/request.csr" -subj "/CN=$service"
openssl x509 -req -in "$output_dir/request.csr" \
  -CA "$certs_dir/ca.pem" -CAkey "$certs_dir/ca-key.pem" \
  -set_serial "0x$(openssl rand -hex 16)" -days 365 \
  -out "$output_dir/certificate.pem" \
  -extfile <(printf '%s\n' \
    "subjectAltName=URI:spiffe://macro.com/local/$service" \
    'basicConstraints=critical,CA:FALSE' \
    'keyUsage=critical,digitalSignature' \
    'extendedKeyUsage=serverAuth,clientAuth')
chmod 600 "$output_dir/private-key.pem"
rm -f "$output_dir/request.csr"
