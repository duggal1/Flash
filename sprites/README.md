# Flash personal voice agent on Fly.io Sprites

Turn a voice note into a transcript and, optionally, a summary and actionable tasks. This is a separate companion to the local Flash macOS app.

## Setup

1. Create a Sprite in your Fly.io organization.
2. In the Fly.io dashboard, open Sprites → Connectors → Add connector → Deepgram. Enter your Deepgram key there, grant your Sprite access, and copy the connection ID from the API usage example.
3. Inside the Sprite, clone this repository and run:

```sh
git clone https://github.com/duggal1/Flash.git
cd Flash
DEEPGRAM_CONNECTION_ID=YOUR_CONNECTION_ID node sprites/agent.mjs /path/to/recording.wav
```

For AI action planning, also authorize an OpenRouter connector and set OPENROUTER_CONNECTION_ID and AGENT_MODEL to your connection ID and chosen model. No provider API keys belong inside the Sprite.

Sprites 2 uses http://sprite.internal/v1/gateway by default. For older Sprites, set SPRITES_GATEWAY=https://api.sprites.dev/v1/gateway.

Supported formats: WAV, MP3, M4A, OGG, FLAC and WebM, up to 32 MiB. Audio is sent to Deepgram; optional transcripts are sent to OpenRouter. Use only audio you have permission to process. Provider requests may incur charges.

## Demo verification

Run the command inside an authorized Sprite with a short recording. Show the resulting JSON transcript and, with OpenRouter enabled, the action plan. A repository commit alone does not establish a working Sprite deployment or hackathon eligibility.

Official setup: https://fly.io/sprites/ecosystem/
