import { t } from './i18n';
const sampleRate = 48_000;
const wavHeaderBytes = 44;

function writeTag(view: DataView, offset: number, tag: string) {
  for (let index = 0; index < tag.length; index++) {
    view.setUint8(offset + index, tag.charCodeAt(index));
  }
}

export function pcmWav(channels: readonly Float32Array[]): ArrayBuffer {
  const frames = channels[0].length;
  const bytesPerFrame = channels.length * 2;
  const dataSize = frames * bytesPerFrame;
  const output = new ArrayBuffer(wavHeaderBytes + dataSize);
  const view = new DataView(output);
  writeTag(view, 0, "RIFF");
  view.setUint32(4, output.byteLength - 8, true);
  writeTag(view, 8, "WAVE");
  writeTag(view, 12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, channels.length, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * bytesPerFrame, true);
  view.setUint16(32, bytesPerFrame, true);
  view.setUint16(34, 16, true);
  writeTag(view, 36, "data");
  view.setUint32(40, dataSize, true);

  let offset = wavHeaderBytes;
  for (let frame = 0; frame < frames; frame++) {
    for (const channel of channels) {
      const value = Math.max(-1, Math.min(1, channel[frame]));
      view.setInt16(offset, Math.round(value * (value < 0 ? 32_768 : 32_767)), true);
      offset += 2;
    }
  }
  return output;
}

export async function convertShutterWav(file: File, channels: 1 | 2): Promise<ArrayBuffer> {
  // Decode at the camera's sample rate, then render the first second with the
  // selected channel layout. Web Audio applies its standard speaker downmix.
  const decoder = new OfflineAudioContext(1, 1, sampleRate);
  const decoded = await decoder.decodeAudioData(await file.arrayBuffer()).catch(() => {
    throw new Error(t('无法解码此音频，请选择受支持的音频文件。'));
  });
  if (!decoded.length) throw new Error(t('源音频没有可用的采样。'));

  const context = new OfflineAudioContext(channels, Math.min(decoded.length, sampleRate), sampleRate);
  const source = context.createBufferSource();
  source.buffer = decoded;
  source.connect(context.destination);
  source.start();
  const clip = await context.startRendering();
  return pcmWav(Array.from({ length: channels }, (_, channel) => clip.getChannelData(channel)));
}
