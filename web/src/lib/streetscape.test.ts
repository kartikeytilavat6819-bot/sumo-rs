import { describe, expect, it } from 'vitest';
import { SAMPLE_NET_XML } from '../data/sceneSample';
import { parseNetXml } from './netScene';
import { buildStreetscape, offsetPolyline, pushRibbon, RoadIndex, type TriangleSoup } from './streetscape';

const network = parseNetXml(SAMPLE_NET_XML);
const layout = buildStreetscape(network);

/** Signed Y of the face normal of triangle `index` in a soup. */
function normalY(soup: TriangleSoup, index: number): number {
  const p = soup.positions.slice(index * 9, index * 9 + 9);
  const ux = p[3] - p[0];
  const uz = p[5] - p[2];
  const vx = p[6] - p[0];
  const vz = p[8] - p[2];
  return uz * vx - ux * vz;
}

describe('streetscape layout', () => {
  it('offsets polylines to the left of travel', () => {
    expect(offsetPolyline([{ x: 0, y: 0 }, { x: 10, y: 0 }], 2)).toEqual([
      { x: 0, y: 2 },
      { x: 10, y: 2 },
    ]);
  });

  it('winds every flat surface to face up', () => {
    for (const soup of [layout.road, layout.markings, layout.sidewalks, layout.planting]) {
      const triangles = soup.positions.length / 9;
      expect(triangles).toBeGreaterThan(0);
      for (let index = 0; index < triangles; index += 1) {
        const ys = [1, 4, 7].map((offset) => soup.positions[index * 9 + offset]);
        if (ys[0] !== ys[1] || ys[1] !== ys[2]) continue; // curb walls are vertical
        expect(normalY(soup, index)).toBeGreaterThan(0);
      }
    }
    const ribbon: TriangleSoup = { positions: [], colors: [] };
    pushRibbon(ribbon, [{ x: 0, y: 0 }, { x: 0, y: 10 }], 1, -1, 0, [1, 1, 1]);
    expect(normalY(ribbon, 0)).toBeGreaterThan(0);
  });

  it('keeps trees, lights, shrubs and buildings off the carriageway', () => {
    const roads = new RoadIndex(network);
    for (const placement of [...layout.trees, ...layout.lights, ...layout.shrubs, ...layout.buildings]) {
      expect(roads.occupied(placement.x, -placement.z)).toBe(false);
    }
    expect(layout.trees.length).toBeGreaterThan(20);
    expect(layout.lights.length).toBeGreaterThan(4);
    expect(layout.buildings.length).toBeGreaterThan(4);
  });

  it('marks the signalised junction with crosswalks, ramps and one head per lane', () => {
    expect(layout.ramps.length).toBe(8);
    // Four approaches into the traffic_light junction, two lanes each.
    expect(layout.signalHeads.map((head) => head.laneId).sort()).toEqual(
      ['east_in_0', 'east_in_1', 'north_in_0', 'north_in_1', 'south_in_0', 'south_in_1', 'west_in_0', 'west_in_1'].sort(),
    );
  });

  it('is deterministic', () => {
    expect(buildStreetscape(network)).toEqual(layout);
  });

  it('places bus shelters only on bus lanes and maps signal connections to lanes', () => {
    const xml = `<net>
      <edge id="a" from="w" to="c">
        <lane id="a_0" index="0" allow="bus" width="3.5" shape="-120,-1.75 -10,-1.75"/>
        <lane id="a_1" index="1" width="3.5" shape="-120,-5.25 -10,-5.25"/>
      </edge>
      <junction id="c" type="traffic_light" x="0" y="0" shape="-10,-8 10,-8 10,8 -10,8"/>
      <junction id="w" type="priority" x="-120" y="0"/>
      <connection from="a" to="b" fromLane="0" toLane="0" tl="c" linkIndex="3"/>
    </net>`;
    const scene = parseNetXml(xml);
    expect(scene.signalLinks).toEqual([{ tlId: 'c', linkIndex: 3, fromLaneId: 'a_0' }]);
    expect(scene.junctions[0].shape).toHaveLength(4);
    const custom = buildStreetscape(scene);
    expect(custom.shelters).toHaveLength(1);
    expect(custom.signalHeads.find((head) => head.laneId === 'a_0')?.links).toEqual([{ tlId: 'c', linkIndex: 3 }]);
    expect(buildStreetscape(network).shelters).toHaveLength(0);
  });
});
