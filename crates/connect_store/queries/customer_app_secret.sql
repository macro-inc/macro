SELECT client_id, secret_ciphertext, secret_nonce, secret_encrypted_data_key,
secret_kms_key_id, secret_encryption_version FROM customer_app_clients
WHERE app_id = $1 AND client_id = $2 ORDER BY updated_at DESC LIMIT 1
