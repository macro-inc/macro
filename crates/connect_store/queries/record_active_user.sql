INSERT INTO usage_users (customer_id, period, external_user_id) VALUES ($1, date_trunc('month', now() AT TIME ZONE 'utc')::date, $2) ON CONFLICT DO NOTHING
