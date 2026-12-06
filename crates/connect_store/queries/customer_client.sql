SELECT client_id, secret_ciphertext, secret_nonce, secret_encrypted_data_key,
secret_kms_key_id, secret_encryption_version FROM customer_clients
WHERE customer_id = $1 AND app_id = $2 AND
(($3::text IS NULL AND replaced_at IS NULL) OR client_id = $3) LIMIT 1
