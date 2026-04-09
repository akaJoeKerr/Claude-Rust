# API Key Pool Configuration Guide

## Overview

Joker supports automatic API key rotation to help you manage multiple API keys that have hourly/daily quota limits. When one keyruns out of quota, Joker will automatically switch to the next available key.

## How It Works

1. **Key Rotation**: When a quota error is detected (HTTP 429, quota exceeded, rate limit), Joker automatically rotates to the next API key
2. **Cycling**: After using the last key, it cycles back to the first key
3. **Logging**: All key rotations are logged to help you track usage
4. **Compatibility**: Works with any OpenAI-compatible API (Anthropic, local models, etc.)

## Configuration Options

### Option 1: Single API Key (No Rotation)
```toml
[api]
api_key = "sk-ant-api03-your-key-here"
```

### Option 2: Multiple API Keys (Automatic Rotation)
```toml
[api]
api_keys = [
    "sk-ant-api03-first-key-here",
    "sk-ant-api03-second-key-here",
    "sk-ant-api03-third-key-here",
]
```

### Option 3: Both (api_keys takes precedence)
```toml
[api]
api_key = "sk-ant-api03-backup-key"
api_keys = [
    "sk-ant-api03-first-key-here",
    "sk-ant-api03-second-key-here",
]
# In this case, api_keys will be used for rotation
```

## Setup Instructions

1. **Copy the example config**:
   ```bash
   # On Windows
   cp config.example.toml config.toml

   # Or edit directly in your joker directory
   ```

2. **Edit your config.toml**:
   ```toml
   [api]
   base_url = "http://127.0.0.1:8050/v1"  # Your API endpoint
   api_keys = [
       "your-first-api-key",
       "your-second-api-key",
       "your-third-api-key",
   ]
   model = "your-model-name"
   ```

3. **Restart Joker**:
   ```bash
   ./joker.exe -i
   ```

## Key Rotation Triggers

Joker will rotate API keys when it detects:
- HTTP 429 (Too Many Requests)
- "quota exceeded" in error message
- "rate_limit" in error message
- "insufficient_quota" in error message

## Example Scenario

You have 3 API keys, each with a 5-hour quota reset:

```
Time 00:00 - Using Key 1 ✅
Time 02:30 - Key 1 quota exceeded ⚠️
           → Auto-switch to Key 2
Time 05:00 - Key 2 quota exceeded ⚠️
           → Auto-switch to Key 3
Time 07:30 - Key 3 quota exceeded ⚠️
           → Auto-switch to Key 1 (5h reset)
```

## Monitoring

Joker logs key rotation events:

```
[WARN] API error: Quota exceeded for this request
[WARN] Quota error detected, rotating API key...
[WARN] Rotated to API key 2/3
```

## Tips

1. **Stagger Your Keys**: Get API keys at different times to maximize coverage
2. **Monitor Usage**: Check logs to see how often keys are rotated
3. **Update Regularly**: Add/remove keys as your usage patterns change
4. **Keep Your Base URL Consistent**: All keys should work with the same base_url

## Troubleshooting

**All keys failed?**
- Check that all keys are valid
- Verify base_url is correct
- Check network connectivity
- Look for error messages in the logs

**Key not rotating?**
- Check that `api_keys` (plural) is used in config
- Verify the error message contains quota-related keywords
- Check that you have multiple keys configured

**Environment Variable Support:**
You can also use environment variables:
```bash
# Single key
export ANTHROPIC_API_KEY="sk-ant-api03-your-key"

# Note: Multi-key rotation currently requires config.toml
```
