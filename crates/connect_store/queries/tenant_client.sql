SELECT client_id, mcp_url, secret_ciphertext, secret_nonce, secret_encrypted_data_key,
secret_kms_key_id, secret_encryption_version FROM tenant_clients
WHERE customer_id = $1 AND app_id = $2 AND tenant = $3
AND ($4::text IS NULL OR client_id = $4) ORDER BY updated_at DESC LIMIT 1
