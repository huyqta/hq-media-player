#!/bin/sh
# Regenerates the test files: half a second of sine, 440 Hz left and 880 Hz
# right. Needs ffmpeg with libmp3lame, libvorbis and libopus.
set -eu
cd "$(dirname "$0")"

sine() { # output sample_rate codec options...
    out=$1 rate=$2
    shift 2
    ffmpeg -hide_banner -loglevel error -y \
        -f lavfi -i "aevalsrc=0.5*sin(2*PI*440*t)|0.5*sin(2*PI*880*t):s=$rate:d=0.5" \
        -metadata title="Bài thử" -metadata artist="Nghệ sĩ" -metadata album="Album" \
        -fflags +bitexact -flags:a +bitexact "$@" "$out"
}

sine sine.flac 44100 -c:a flac
sine sine.mp3 44100 -c:a libmp3lame -b:a 128k
sine sine-aac.m4a 44100 -c:a aac -b:a 128k
sine sine-alac.m4a 44100 -c:a alac
sine sine.ogg 44100 -c:a libvorbis -q:a 4
sine sine.opus 48000 -c:a libopus -b:a 96k
sine sine.wav 44100 -c:a pcm_s16le
sine sine.aiff 44100 -c:a pcm_s16be
