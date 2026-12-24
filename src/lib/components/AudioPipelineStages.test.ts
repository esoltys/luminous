import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render } from "@testing-library/svelte";
import AudioPipelineStages from "./AudioPipelineStages.svelte";
import { playerStore } from "../stores/player.svelte";
import type { AudioPipelineInfo } from "../types";

function pipeline(overrides: Partial<AudioPipelineInfo> = {}): AudioPipelineInfo {
  return {
    quality_tier: "hi-res",
    input_source: "collection",
    input_format: "FLAC",
    input_codec: "flac",
    input_sample_rate: 48_000,
    input_bit_depth: 24,
    input_channels: 2,
    decoder_name: "Symphonia FLAC decoder",
    headroom: "32-bit float PCM",
    loudness_source: "disabled",
    eq_enabled: false,
    eq_active_bands_count: 0,
    limiter: "-1.0 dBTP True Peak limiter",
    output_sample_rate: 44_100,
    output_channels: 2,
    output_format: "16-bit integer PCM",
    output_device_name: "USB DAC",
    output_backend: "WASAPI Exclusive",
    output_bypasses_mixer: true,
    output_fell_back: false,
    output_hardware_volume: true,
    ...overrides,
  };
}

describe("AudioPipelineStages", () => {
  it("shows no transition when none is planned", () => {
    const { queryByText } = render(AudioPipelineStages, { pipeline: pipeline() });
    expect(queryByText("Next transition")).not.toBeInTheDocument();
  });

  it("shows the planned transition's style and, when matched, both tempos (#2765)", () => {
    const { getByText } = render(AudioPipelineStages, {
      pipeline: pipeline({
        upcoming_transition: { style: "blend", outgoing_bpm: 120.2, incoming_bpm: 123.9 },
      }),
    });
    expect(getByText("Next transition")).toBeInTheDocument();
    expect(getByText("Beat-matched blend")).toBeInTheDocument();
    expect(getByText("120 → 124 BPM")).toBeInTheDocument();
  });

  it("names a plain crossfade without tempos", () => {
    const { getByText, queryByText } = render(AudioPipelineStages, {
      pipeline: pipeline({ upcoming_transition: { style: "crossfade" } }),
    });
    expect(getByText("Crossfade")).toBeInTheDocument();
    expect(queryByText(/BPM/)).not.toBeInTheDocument();
  });

  it("shows a resampled track as resampled to the output rate", () => {
    // The backend reports the rate it resamples to: the output rate.
    const { getByText, queryByText } = render(AudioPipelineStages, {
      pipeline: pipeline({ resample_rate: 44_100 }),
    });

    expect(getByText("Resampled")).toBeInTheDocument();
    expect(getByText("Resampled to 44.1 kHz")).toBeInTheDocument();
    expect(queryByText("Direct rate")).not.toBeInTheDocument();
  });

  it("shows a track at the device's rate as direct", () => {
    const { getByText } = render(AudioPipelineStages, {
      pipeline: pipeline({ input_sample_rate: 44_100 }),
    });

    expect(getByText("Direct rate")).toBeInTheDocument();
    expect(getByText("Direct (no resampling)")).toBeInTheDocument();
  });

  it("never calls shared output bit-perfect or direct", () => {
    // Untouched by Luminous, but the system mixer comes after it.
    const { getByText, queryByText } = render(AudioPipelineStages, {
      pipeline: pipeline({
        input_sample_rate: 44_100,
        output_backend: "CPAL",
        output_bypasses_mixer: false,
        output_fell_back: true,
      }),
    });

    expect(queryByText("Bit-perfect")).not.toBeInTheDocument();
    expect(queryByText("Direct rate")).not.toBeInTheDocument();
    expect(queryByText("Processed")).not.toBeInTheDocument();
    expect(getByText("System mixer")).toBeInTheDocument();
    expect(getByText("None in Luminous; the system mixer may convert")).toBeInTheDocument();
  });

  it("calls an untouched track on a bit-perfect output bit-perfect", () => {
    const { getByText } = render(AudioPipelineStages, {
      pipeline: pipeline({ input_sample_rate: 44_100 }),
    });

    expect(getByText("Bit-perfect")).toBeInTheDocument();
  });

  it("calls a sped-up or slowed-down track processed, not bit-perfect (#2142)", () => {
    playerStore.playbackSpeed = 1.25;
    try {
      const { getByText, queryByText } = render(AudioPipelineStages, {
        pipeline: pipeline({ input_sample_rate: 44_100 }),
      });
      expect(queryByText("Bit-perfect")).not.toBeInTheDocument();
      expect(getByText("Processed")).toBeInTheDocument();
      expect(getByText("Playback speed")).toBeInTheDocument();
      expect(getByText("1.25×")).toBeInTheDocument();
    } finally {
      playerStore.playbackSpeed = 1;
    }
  });

  it("shows hardware volume control and preserves bit-perfect status", () => {
    const { getByText } = render(AudioPipelineStages, {
      pipeline: pipeline({
        input_sample_rate: 44_100,
        output_hardware_volume: true,
      }),
    });

    expect(getByText("Volume control")).toBeInTheDocument();
    expect(getByText("Hardware (bit-perfect)")).toBeInTheDocument();
    expect(getByText("Bit-perfect")).toBeInTheDocument();
  });

  it("shows software volume mode when hardware volume is not available", () => {
    const { getByText } = render(AudioPipelineStages, {
      pipeline: pipeline({
        input_sample_rate: 44_100,
        output_hardware_volume: false,
      }),
    });

    expect(getByText("Volume control")).toBeInTheDocument();
    expect(getByText("Software")).toBeInTheDocument();
  });

  it("shows the half-rate AAC core note only when input_aac_core_only is true", () => {
    const { getByText, rerender, queryByText } = render(AudioPipelineStages, {
      pipeline: pipeline({
        input_source: "stream",
        input_format: "AAC",
        input_codec: "aac",
        input_sample_rate: 24_000,
        decoder_name: "Symphonia AAC decoder",
        input_aac_core_only: true,
      }),
    });

    expect(getByText("Half-rate AAC core only (reduced quality)")).toBeInTheDocument();

    rerender({
      pipeline: pipeline({
        input_source: "stream",
        input_format: "AAC",
        input_codec: "aac",
        input_sample_rate: 48_000,
        decoder_name: "Media Foundation AAC",
        input_aac_core_only: false,
      }),
    });

    expect(queryByText("Half-rate AAC core only (reduced quality)")).not.toBeInTheDocument();
  });
});
