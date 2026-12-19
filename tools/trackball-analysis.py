"""Analyze movement-only Raw Input CSVs. No device access; Python 3.10+.

python tools/trackball-analysis.py [file.csv ...]
Use --axis y for vertical strokes. Do not interpret an input gap as a physical stop.
"""
import argparse
import csv
import os
from bisect import bisect_left, bisect_right
from itertools import pairwise
from pathlib import Path
from statistics import median


def analyze(path, axis):
    with path.open(encoding='utf-8-sig', newline='') as stream:
        rows = [(int(r['arrival_us']), int(r['d' + axis])) for r in csv.DictReader(stream)]
    rows = [(t, x) for t, x in rows if 500_000 <= t < 9_500_000]
    if len(rows) < 2:
        raise ValueError(f'{path}: insufficient movement')
    ts, values = zip(*rows)
    starts = [ts[0]]
    gaps = []
    for i, (t, u) in enumerate(pairwise(ts)):
        if u < t:
            raise ValueError(f'{path}: non-monotonic timestamps')
        if u - t >= 3_000:
            starts.append(u)
        if u - t < 40_000:
            continue
        # Only retain gaps with net movement in the same direction on both sides.
        before = sum(values[bisect_right(ts, t - 40_000):i + 1])
        after = sum(values[i + 1:bisect_left(ts, u + 40_000)])
        if before * after > 0:
            # Number of movement events in the first 12 ms after resumption.
            gaps.append((u - t, abs(values[i + 1]), bisect_left(ts, u + 12_000) - i - 1))
    intervals = [b - a for a, b in pairwise(starts)]
    return intervals, gaps


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('files', nargs='*', type=Path)
    parser.add_argument('--axis', choices=['x', 'y'], default='x')
    args = parser.parse_args()
    paths = args.files or sorted((Path(os.environ['LOCALAPPDATA']) / 'M2R-Trackball-Probe').glob('*.csv'))
    all_gaps = []
    print('file: median_group_ms, groups/s, same_direction_gaps>=40ms')
    for path in paths:
        intervals, gaps = analyze(path, args.axis)
        all_gaps.extend(gaps)
        ms = median(intervals) / 1000 if intervals else float('nan')
        print(f'{path.stem}: {ms:.2f}, {(len(intervals)+1)/9:.1f}, {len(gaps)}')
    if all_gaps:
        lengths, first, counts = zip(*all_gaps)
        print(f'axis={args.axis} gaps={len(first)} median_gap_ms={median(lengths)/1000:.1f} '
              f'max_gap_ms={max(lengths)/1000:.1f} first_abs_median={median(first)} '
              f'first_abs_max={max(first)} first_abs_le2={sum(x <= 2 for x in first)} '
              f'events_in_12ms_median={median(counts)} events_in_12ms_max={max(counts)}')


if __name__ == '__main__':
    main()
