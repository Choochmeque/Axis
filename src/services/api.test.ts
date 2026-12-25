import { invoke } from '@tauri-apps/api/core';
import { describe, expect, it } from 'vitest';
import { agentApi, avatarApi } from './api';

describe('api', () => {
  it('reads an avatar as a data URL', async () => {
    await avatarApi.getDataUrl('/cache/avatar.png');

    expect(invoke).toHaveBeenCalledWith('get_avatar_data_url', { path: '/cache/avatar.png' });
  });

  it('calls the agent commands that the Android app answers itself', async () => {
    await agentApi.connect();
    await agentApi.setup();

    expect(invoke).toHaveBeenCalledWith('agent_connect');
    expect(invoke).toHaveBeenCalledWith('agent_setup');
  });
});
