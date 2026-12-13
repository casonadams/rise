use rise_core::sim::Landscape;

pub(super) fn backdrop(landscape: Landscape, width: i32, height: i32) -> String {
    let [high, light, shadow] = match landscape {
        Landscape::Heartland => ["#b8b174", "#e0d597", "#b3a368"],
        Landscape::Highlands => ["#b3996d", "#e2cd9b", "#99805b"],
        Landscape::Woodlands => ["#7f9e68", "#bcc780", "#749465"],
        Landscape::Riverlands => ["#8aa873", "#c7c78b", "#769866"],
        Landscape::Archipelago => ["#90a858", "#dbd881", "#77a562"],
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}">
        <defs>
          <linearGradient id="fields" x2=".33" y2="1"><stop stop-color="{high}"/><stop offset=".44" stop-color="{light}"/><stop offset="1" stop-color="{shadow}"/></linearGradient>
          <radialGradient id="sea"><stop stop-color="#20697d"/><stop offset=".79" stop-color="#104358"/><stop offset="1" stop-color="#092e40"/></radialGradient>
          <pattern id="current" width="68" height="48" patternUnits="userSpaceOnUse">
            <path d="M4 7q5 -4 10 0t10 0M14 12h7M33 31q5 -4 10 0t10 0t10 0M46 36h11" fill="none" stroke="#77c3c8" stroke-width="1.2" opacity=".35"/>
            <path d="M5 31h7m25 -20h11" stroke="#b5ede7" opacity=".3"/>
          </pattern>
          <pattern id="pastures" width="130" height="118" patternUnits="userSpaceOnUse">
            <path fill="#5d7640" opacity=".17" d="M1 32Q35 7 66 13T128 1Q84 30 49 27T1 32M76 117q15 -26 50 -32t-50 32"/>
            <path fill="#fff1b3" opacity=".24" d="M5 65Q37 28 128 47Q52 43 5 65M32 106q8 -17 36 -19q-13 15 -36 19"/>
            <path fill="none" stroke="#556541" stroke-width="1.4" opacity=".42" d="M47 71l-4 -5m8 5l2 -7m-5 6v-6M102 33l-3 -4m7 4l2 -5M12 100l-2 -4m6 4l1 -6M20 23l-2 -4m6 3l1 -5M98 90l-3 -6m7 6l2 -5"/>
            <path stroke="#ffedb6" stroke-width="2" opacity=".66" d="M37 14h6m28 25h9m14 30h5M14 87h5m51 15h6M8 53h10"/>
          </pattern>
          <pattern id="planks" width="5" height="10" patternUnits="userSpaceOnUse">
            <rect width="5" height="10" fill="#bf7734"/>
            <path d="M0 1H5M1 2V8" stroke="#fadd90" stroke-width="1.5"/>
            <path d="M0 9H5M4 2V9" stroke="#64351b" stroke-width="1.4"/>
          </pattern>
        </defs>
        <rect width="{width}" height="{height}" fill="url(#sea)"/>
        <rect width="{width}" height="{height}" fill="url(#current)"/>"##
    )
}
