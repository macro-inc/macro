SELECT redirect_uri, client_id, secret_ciphertext AS "secret_ciphertext?",
secret_nonce AS "secret_nonce?", secret_encrypted_data_key AS "secret_encrypted_data_key?",
secret_kms_key_id AS "secret_kms_key_id?", secret_encryption_version AS "secret_encryption_version?"
FROM oauth_clients WHERE issuer = $1 AND client_id = $2
ORDER BY replaced_at IS NOT NULL, replaced_at DESC LIMIT 1
