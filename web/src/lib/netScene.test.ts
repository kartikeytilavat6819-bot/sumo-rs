import { describe, expect, it } from 'vitest';
import { SAMPLE_NET_XML } from '../data/sceneSample';
import { laneSegments, parseNetXml, sumoToWorld } from './netScene';

describe('net.xml scene reader', () => {
  const network = parseNetXml(SAMPLE_NET_XML);

  it('reads lanes, widths, speeds and junctions', () => {
    expect(network.lanes).toHaveLength(16);
    expect(network.junctions).toHaveLength(5);
    const lane = network.lanes.find((entry) => entry.id === 'east_in_0')!;
    expect(lane.edgeId).toBe('east_in');
    expect(lane.widthM).toBeCloseTo(3.5);
    expect(lane.speedMps).toBeCloseTo(13.89);
    expect(lane.shape).toEqual([
      { x: 100, y: 1.75 },
      { x: 12, y: 1.75 },
    ]);
  });

  it('derives bounds from lane shapes and junctions', () => {
    expect(network.bounds).toEqual({ minX: -100, minY: -100, maxX: 100, maxY: 100 });
  });

  it('falls back to the default lane width when the attribute is missing', () => {
    const minimal = '<net><edge id="e"><lane id="e_0" shape="0,0 10,0"/></edge></net>';
    expect(parseNetXml(minimal).lanes[0].widthM).toBeCloseTo(3.2);
  });

  it('rejects payloads that are not networks or have no lane shapes', () => {
    expect(() => parseNetXml('<routes></routes>')).toThrow(/missing <net> element/);
    expect(() => parseNetXml('<net><junction id="j" x="0" y="0"/></net>')).toThrow(/no <lane> shapes/);
  });

  it('splits lanes into flat rendered segments', () => {
    const segments = laneSegments(network.lanes.find((entry) => entry.id === 'east_in_0')!);
    expect(segments).toHaveLength(1);
    expect(segments[0].lengthM).toBeCloseTo(88.05);
    expect(segments[0].widthM).toBeCloseTo(3.5);
    expect(segments[0].x).toBeCloseTo(56);
    expect(segments[0].z).toBeCloseTo(-1.75);
    expect(segments[0].rotationY).toBeCloseTo(Math.PI);
  });
});

describe('SUMO to Three.js coordinates', () => {
  it('maps y to -z and keeps the x axis', () => {
    expect(sumoToWorld(10, 20, 90)).toEqual({ x: 10, z: -20, rotationY: 0 });
  });

  it('turns headings clockwise from north into Three.js yaw', () => {
    expect(sumoToWorld(0, 0, 0).rotationY).toBeCloseTo(Math.PI / 2);
    expect(sumoToWorld(0, 0, 180).rotationY).toBeCloseTo(-Math.PI / 2);
    expect(sumoToWorld(0, 0, 270).rotationY).toBeCloseTo(-Math.PI);
  });
});
