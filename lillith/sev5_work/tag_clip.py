#!/usr/bin/env python3
import json, os, sys
clip = sys.argv[1]
v2 = os.environ.get('LILLITH_V2', '/workspace/lillith/assets/generated_v2')
p = f'{v2}/{clip}/{clip}.json'
j = json.load(open(p))
tags = set(j.get('tags') or [])
tags.update(['baked_motion', 'lonely_idle', 'variant_of:perch_sit'])
j['tags'] = sorted(tags)
j['severity'] = 5
j['system'] = False
j['seat_y'] = 240
json.dump(j, open(p, 'w'), indent=1)
print('tagged', clip, 'frames', j.get('frame_count'), 'sev', j['severity'], 'tags', j['tags'])
