/**
 * Synthetic SUMO network used by tests and the manual scene check.
 *
 * It is hand-authored (not exported from a real project) and exists only to
 * exercise the net.xml reader: four arms, two 3.5 m lanes per direction, one
 * signalized center junction. Traffic-light *states* still come from the
 * snapshot stream.
 */
export const SAMPLE_NET_XML = `<?xml version="1.0" encoding="UTF-8"?>
<net version="1.28.0">
    <edge id="east_in" from="center" to="east">
        <lane id="east_in_0" index="0" speed="13.89" length="88.00" width="3.50" shape="100.00,1.75 12.00,1.75"/>
        <lane id="east_in_1" index="1" speed="13.89" length="88.00" width="3.50" shape="100.00,5.25 12.00,5.25"/>
    </edge>
    <edge id="east_out" from="east" to="center">
        <lane id="east_out_0" index="0" speed="13.89" length="88.00" width="3.50" shape="12.00,-1.75 100.00,-1.75"/>
        <lane id="east_out_1" index="1" speed="13.89" length="88.00" width="3.50" shape="12.00,-5.25 100.00,-5.25"/>
    </edge>
    <edge id="west_in" from="west" to="center">
        <lane id="west_in_0" index="0" speed="13.89" length="88.00" width="3.50" shape="-100.00,-1.75 -12.00,-1.75"/>
        <lane id="west_in_1" index="1" speed="13.89" length="88.00" width="3.50" shape="-100.00,-5.25 -12.00,-5.25"/>
    </edge>
    <edge id="west_out" from="center" to="west">
        <lane id="west_out_0" index="0" speed="13.89" length="88.00" width="3.50" shape="-12.00,1.75 -100.00,1.75"/>
        <lane id="west_out_1" index="1" speed="13.89" length="88.00" width="3.50" shape="-12.00,5.25 -100.00,5.25"/>
    </edge>
    <edge id="north_in" from="north" to="center">
        <lane id="north_in_0" index="0" speed="13.89" length="88.00" width="3.50" shape="1.75,100.00 1.75,12.00"/>
        <lane id="north_in_1" index="1" speed="13.89" length="88.00" width="3.50" shape="5.25,100.00 5.25,12.00"/>
    </edge>
    <edge id="north_out" from="center" to="north">
        <lane id="north_out_0" index="0" speed="13.89" length="88.00" width="3.50" shape="-1.75,12.00 -1.75,100.00"/>
        <lane id="north_out_1" index="1" speed="13.89" length="88.00" width="3.50" shape="-5.25,12.00 -5.25,100.00"/>
    </edge>
    <edge id="south_in" from="south" to="center">
        <lane id="south_in_0" index="0" speed="13.89" length="88.00" width="3.50" shape="1.75,-100.00 1.75,-12.00"/>
        <lane id="south_in_1" index="1" speed="13.89" length="88.00" width="3.50" shape="5.25,-100.00 5.25,-12.00"/>
    </edge>
    <edge id="south_out" from="center" to="south">
        <lane id="south_out_0" index="0" speed="13.89" length="88.00" width="3.50" shape="-1.75,-12.00 -1.75,-100.00"/>
        <lane id="south_out_1" index="1" speed="13.89" length="88.00" width="3.50" shape="-5.25,-12.00 -5.25,-100.00"/>
    </edge>
    <junction id="center" type="traffic_light" x="0.00" y="0.00"/>
    <junction id="east" type="priority" x="100.00" y="0.00"/>
    <junction id="west" type="priority" x="-100.00" y="0.00"/>
    <junction id="north" type="priority" x="0.00" y="100.00"/>
    <junction id="south" type="priority" x="0.00" y="-100.00"/>
</net>
`;
