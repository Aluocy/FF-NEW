UPDATE settings
SET data = jsonb_set(
    data,
    '{text}',
    data->'text' || '{"baseUrl":"https://api.liu-dada.com/v1","model":"gpt-6.1-sol","protocol":"responses"}'::jsonb
)
WHERE id = 'main'
  AND jsonb_typeof(data->'text') = 'object'
  AND coalesce(data #>> '{text,baseUrl}', '') = ''
  AND coalesce(data #>> '{text,model}', '') = ''
  AND coalesce(data #>> '{text,apiKey}', '') = ''
  AND coalesce(data #>> '{text,protocol}', '') = '';
