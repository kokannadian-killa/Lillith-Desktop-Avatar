# strip.sh clip take crop(w:h:x:y) -> review_<clip>_<take>.png, 8 frames
c=$1;t=$2;cr=$3;f=/workspace/lillith/assets/source/video/$c/${c}_v3_$t.mp4
n=$(ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames -of csv=p=0 $f | head -1)
st=$(( n/8 ))
ffmpeg -v error -y -i $f -vf "select=not(mod(n\,$st)),crop=$cr,scale=-1:400,tile=9x1" -frames:v 1 review_${c}_$t.png
