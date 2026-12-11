# Dataset acquisition and licensing assessment

**Phase 0 research. Date: 2026-12-10. Status: for owner review. Nothing in the repository was changed; no dataset was downloaded.**

**I am not a lawyer and this is not legal advice.** It is a reading of the providers' own pages on one day. Every point that depends on legal interpretation is labelled **[ASSUMPTION]**; they are collected in §8 for a lawyer.

## 0. How to read this document

| Tag | Meaning |
|---|---|
| **[VERIFIED: read at `<url>` on 2026-12-10]** | I opened that page (or PDF) today and the statement is taken from it. |
| **[UNVERIFIED]** | I could not open the provider's page (site down, bot wall, 403/404). The licence shown is what the page is *reported* to say; do not rely on it. |
| **[ASSUMPTION]** | A legal or technical assumption that must be confirmed. |
| **[PROPOSAL]** | My recommendation; the owner decides. |
| **[ESTIMATE]** | A size worked out from a few measured tile sizes (HTTP `HEAD` requests only), not from a full listing. |

Method: provider pages fetched on 2026-12-10; three licence PDFs (Copernicus DEM, HydroSHEDS v1, AVISO) were read in full text; GitHub, Zenodo and Hugging Face APIs were queried for licence fields. Tile formats and sizes were confirmed with `HEAD` requests against public buckets. No tile was downloaded; `/tmp/claude-1000/s/455378919419/scratchpad/datasets/` is empty.

Sizes: "pilot" means one area of about 100 × 100 km; "Americas" means all of North and South America.

### Headline

- **Green (attribution only):** US federal data (3DEP, NHDPlus HR/3DHP, NWIS, Landsat, Slab2, NOAA CUDEM/CRM/ETOPO, NASA NASADEM/SRTM/GEDI), GEBCO, CHELSA, CHIRPS, Canada HRDEM/MRDEM, INEGI, and the CC BY 4.0 group (ArcticDEM, HydroSHEDS **v2**, HydroLAKES, HydroATLAS, GLWD v2, GRWL, SWORD, Global Mangrove Watch, tidal marshes, tidal flats, Macrostrat, GMRT, ERA5, WorldCover, EarthByte).
- **Amber (conditions, or unsettled for weights):** Copernicus DEM (its own licence, not CC BY), HydroSHEDS **v1** family (WWF licence), AW3D30, FES tides, MERIT under its ODbL option, Geomorpho90m, Köppen-Geiger, PRISM, and everything with no stated licence (SRTM15+, CRUST1.0, LITHO1.0, TerraClimate, MDE-Ar).
- **Red:** FABDEM, MERIT under its NC option, MERIT-Basins, TanDEM-X 90 m, WorldClim, TPXO, Smithsonian GVP, GEM Global Active Faults and OSM coastlines (share-alike), Google Earth Engine as a platform, and two ML shortcuts (Major TOM Core-DEM; the Terrain Diffusion weights).
- **One finding inside the repo:** `THIRD_PARTY.md` allows only "MIT, Apache-2.0, BSD, ISC, Zlib, CC0, 0BSD or public domain". **CC BY is not on that list**, and neither is the Copernicus DEM licence. Most of the useful corpus is CC BY 4.0. Either the allow-list changes, or nothing derived from those datasets may be embedded in a binary (§8, Q1).

---

## 1. Per-dataset assessment

Columns: *Product and version · Variables · Resolution, coverage, datum, CRS · Format and access · Size · Licence*. "Derived" in the licence column means statistics, trained weights and generated terrain.

### 1.1 Elevation

| Product | Variables; resolution; coverage; datum/CRS | Format and programmatic access | Size (pilot / Americas) | Licence and terms |
|---|---|---|---|---|
| **USGS 3DEP** — 1 m DEM (project-based), S1M seamless 1 m (in production since mid-2025), 1/3″ seamless (~10 m), 1″ seamless (~30 m), Alaska 2″, Alaska IfSAR 5 m | Bare-earth elevation. 1 m: limited but growing US coverage, UTM. 1/3″: CONUS, Hawaii, territories, limited Alaska. 1″: CONUS, Alaska, most of Canada and Mexico. IfSAR 5 m: Alaska only, Albers. "Standard DEMs … contain flattened water surfaces." Vertical datum is not on the product page; USGS FAQ search results say NAD83 horizontal, NAVD88 in CONUS, and local or mean-sea-level datums in Alaska, Hawaii and territories **[UNVERIFIED: the FAQ page returned 404; confirm from each tile's metadata]**. | GeoTIFF/COG. Anonymous HTTPS/S3: `prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/{1m,13,1}/…` (confirmed by `HEAD`). TNM API and downloader. Lidar point clouds: `s3://usgs-lidar-public` (EPT, anonymous) and `s3://usgs-lidar` (LAZ, **requester pays**). No registration. | Measured: 1/3″ 1° tile = 423 MB; 1″ 1° tile = 53 MB; 1 m 10 km tile = 37–257 MB. Pilot: 1/3″ 0.4–1.7 GB; 1 m 5–25 GB **[ESTIMATE]**. Americas: 1/3″ CONUS ≈ 350–450 GB; 1″ ≈ 150 GB; 1 m = tens of TB **[ESTIMATE]**. | "Map services and data downloaded from The National Map are free and in the public domain. There are no restrictions"; credit requested: "Map services and data available from U.S. Geological Survey, National Geospatial Program." **[VERIFIED: read at https://www.usgs.gov/faqs/what-are-terms-uselicensing-map-services-and-data-national-map on 2026-12-10]**. Product facts **[VERIFIED: read at https://www.usgs.gov/3d-elevation-program/about-3dep-products-services on 2026-12-10]**; buckets **[VERIFIED: read at https://registry.opendata.aws/usgs-lidar/ on 2026-12-10]**. Commercial: yes. Raw redistribution: yes. Derived: yes. Share-alike: no. |
| **NOAA Digital Coast coastal lidar and topobathy** | Lidar point clouds and raster DEMs of US coasts. Horizontal NAD83(2011) UTM (EPT) or geographic (LAZ); "Vertical datums are local orthometric datums, such as NAVD88". Projects are not merged. | `s3://noaa-nos-coastal-lidar-pds` (us-east-1, anonymous): `entwine/`, `laz/`, `dem/`; STAC 1.0.0 catalogue per data type. Data Access Viewer for interactive use. | Pilot: 1–10 GB for DEMs **[ESTIMATE]**. All: not needed. | "NOAA data disseminated through NODD are open to the public and can be used as desired. NOAA requests attribution … it is not permissible to state or imply endorsement by or affiliation with NOAA. If you modify NOAA data, you may not state or imply that it is original, unaltered NOAA data." **[VERIFIED: read at https://registry.opendata.aws/noaa-coastal-lidar/ on 2026-12-10]**. Commercial, redistribution, derived: yes. |
| **NOAA NCEI CUDEM** (Continuously Updated DEM) | Seamless topobathy tiles at 1/9″ (~3 m) and 1/3″ (~10 m). The product page lists Hawaii, Guam, American Samoa, Puerto Rico, USVI, CNMI and four unlabelled tile sets; CONUS coverage and datum are in the per-tile metadata, which returned HTTP 500 today **[UNVERIFIED: datum NAVD88 and CONUS extent]**. | THREDDS, Digital Coast viewer, ISO metadata. NCEI is "migrating data to the cloud … downloads may fail". | Pilot coast: 1–3 GB **[ESTIMATE]**. | No licence on the product page **[VERIFIED: read at https://www.ncei.noaa.gov/products/coastal-elevation-models on 2026-12-10]**. As a NOAA product the NODD statement above and the CRM statement below are the nearest primary text **[ASSUMPTION: same terms apply]**. |
| **NCEI Coastal Relief Model** (vols 1–5, 9, 10 updated 2023; 7, 8 updated 2025) | Topobathy, 1″ (3″ for vol. 6 and old Alaska 24″). New volumes: WGS84, **EGM2008**; vols 9–10: mean sea level. "Pre-2013 CRMs did not convert source data to a common vertical datum." | THREDDS (netCDF), Grid Extract tool. | Pilot: under 100 MB. US coasts: about 10–20 GB **[ESTIMATE]**. | "Products derived primarily from NCEI data are not subject to U.S. copyright protection"; cite NCEI; not for navigation. **[VERIFIED: read at https://www.ncei.noaa.gov/products/coastal-relief-model on 2026-12-10]**. |
| **Copernicus DEM GLO-30 / GLO-90**, release 2024_1 (AWS mirror is the 2021 release, tile list dated 2022) | **Digital surface model** (includes buildings and vegetation). 1.0″ and 3.0″. Horizontal WGS84-G1150 (EPSG:4326), vertical **EGM2008 (EPSG:3855)**. Float32, 1° tiles; no tiles over ocean. | COG on `s3://copernicus-dem-30m` and `s3://copernicus-dem-90m` (eu-central-1, anonymous, confirmed by `HEAD`). Official source: Copernicus Data Space (registration). Also on OpenTopography and Planetary Computer. | Measured: GLO-30 tile 17–40 MB; GLO-90 tile ≈ 5 MB. Pilot: 40–160 MB. Americas: GLO-30 ≈ 130–150 GB; GLO-90 ≈ 20–25 GB **[ESTIMATE]**. | **Not CC BY.** "Licence for Copernicus DEM instance COP-DEM-GLO-30-F Global 30m Full, Free & Open" (and the matching GLO-90-F licence). Rights: "(a) reproduction; (b) distribution; (c) communication to the General Public; (d) adaptation, modification and combination with other data and information", "worldwide and without limitation in time", free of charge. Obligations: the source notice; the modified-data notice; a liability sentence that "shall be added … in a licence or any legal warning or notice covering their distribution"; no implied endorsement; subsequent users must be bound by the same obligations; "If the User breaches any of the obligations … the Licensor may terminate". Airbus keeps the IPR. The licence does not use the word "commercial" either way. **[VERIFIED: read at https://dataspace.copernicus.eu/sites/default/files/media/files/2025-06/copernicus_contributing_mission_data_access_v2_cop_dem_licenses.pdf on 2026-12-10]**. The same PDF also contains the **restricted** licences (general CCM licence, GLO-30-R, EEA-10-R: non-commercial, no redistribution) — do not confuse them. Excluded tiles: the AWS page says "a small subset of tiles covering specific countries are not yet released"; the CDSE page records that the 2023_1 release freed "Armenia, Azerbaijan and Moldova". I found no list naming any Americas tile as restricted **[UNVERIFIED: the restrictions PDF could not be parsed; check `tileList.txt` for the pilot boxes]**. **[VERIFIED: read at https://dataspace.copernicus.eu/explore-data/data-collections/copernicus-contributing-missions/collections-description/COP-DEM and https://registry.opendata.aws/copernicus-dem/ on 2026-12-10]** |
| **NASADEM_HGT v001 / SRTM v3** | 1″, 60°N–56°S, EGM96 geoid, radar surface (near-DSM). | LP DAAC via Earthdata (free login), also OpenTopography and Planetary Computer. | Pilot ≈ 30–100 MB. Americas ≈ 60–80 GB **[ESTIMATE]**. | "Unless the content is marked with a use restriction or license, data provided from a NASA-led mission are licensed as Creative Commons Zero (CC0) … data users are very strongly urged to cite the data". **[VERIFIED: read at https://www.earthdata.nasa.gov/engage/open-data-services-software-policies/data-use-guidance on 2026-12-10]**. The NASADEM product page itself returned 403 **[UNVERIFIED: product facts]**. |
| **ALOS AW3D30** (JAXA) | DSM, about 30 m, GeoTIFF. Version and datum not on the page I could open. | JAXA site; registration historically required. **The JAXA EORC site was down today** ("This website is currently unavailable"). | Similar to GLO-30. | JAXA catalogue page tags it "Commercial Use Allowed (Free of charge)" and defers to the AW3D policy page, which was down. JAXA's general research-data terms: use, modify and distribute without fee; **commercial users "need to notify JAXA thereof in advance"**; credit "XXXX (JAXA)". **[VERIFIED: read at https://earth.jaxa.jp/en/data/2552/index.html and https://earth.jaxa.jp/en/data/policy/ on 2026-12-10]**; product-specific terms **[UNVERIFIED]**. |
| **FABDEM V1-2** (Bristol / Fathom) | Bare-earth correction of GLO-30, 1″. | data.bris.ac.uk. | ≈ GLO-30. | **Trap.** Reported as CC BY-NC-SA 4.0 with separate commercial licensing from Fathom. The Bristol record reset the connection twice and the Fathom page showed no licence text **[UNVERIFIED]**. Treat as RED until read. |
| **MERIT DEM v1.0.3** | Bare-earth-ish, 3″, WGS84 / EGM96, float32 GeoTIFF, 5° tiles. | **Registration** by Google Form; password by email. | Americas ≈ 10–15 GB **[ESTIMATE]**. | "distributed under a dual-license scheme": CC BY-NC 4.0 **or** ODbL 1.0; under ODbL "commercial use permitted, provided derived datasets are released under the same ODbL license." **[VERIFIED: read at https://global-hydrodynamics.github.io/MERIT_DEM/ on 2026-12-10]** |
| **MERIT Hydro v1.0.1** | Flow direction, hydrologically adjusted elevation, upstream area, river width, HAND; 3″. | Same registration. | Americas ≈ 30–50 GB **[ESTIMATE]**. | Same dual licence; the page's own example is that a commercial flood map derived from it "would need to be made public under ODbL". **[VERIFIED: read at https://global-hydrodynamics.github.io/MERIT_Hydro/ on 2026-12-10]** |
| **TanDEM-X 90 m** (DLR) | DSM, 3″, **ellipsoidal heights (WGS84-G1150)**, GeoTIFF. | DLR EOC Geoservice; registration and licence acceptance. | — | "free of charge, but exclusively granted for scientific use"; "A licence for commercial use … is to be purchased separately"; "The transfer of the TanDEM-X 90m DEM to third parties as well as its publication is not permitted." **[VERIFIED: read at https://geoservice.dlr.de/web/dataguide/tdm90/ on 2026-12-10]** |
| **ArcticDEM v4.1 / REMA** (PGC) | DSM from stereo satellite imagery; strips 2 m, mosaics 2/10/32 m. **Ellipsoidal WGS84 heights.** Alaska strips from June 2022 on are not public. | `s3://pgc-opendata-dems/arcticdem/` (anonymous), static STAC and STAC API `https://stac.pgc.umn.edu/api/v1/`. | Pilot 2 m: 5–20 GB; use 10 m or 32 m (under 1 GB) **[ESTIMATE]**. | "Creative Commons Attribution 4.0 International (CC BY 4.0)" **[VERIFIED: read at https://registry.opendata.aws/pgc-arcticdem/ on 2026-12-10]**. Acknowledgement text: "DEMs provided by the Polar Geospatial Center under NSF-OPP awards 1043681, 1559691, 1542736, 1810976, and 2129685." **[VERIFIED: read at https://www.pgc.umn.edu/guides/user-services/acknowledgement-policy/ on 2026-12-10]** |
| **GEDI L2A/L2B** | Lidar footprints (25 m), ground and canopy height, ±51.6°. Useful only as a DSM-to-DTM check. | Earthdata. | Large; not needed. | NASA CC0 statement as for NASADEM. Product page returned 403 **[UNVERIFIED: product facts]**. |
| **OpenTopography** (access layer) | Hosts 3DEP, GLO-30/90, NASADEM, AW3D30, ArcticDEM, ANADEM, GEDTM and others. | REST API with a personal key. | — | "Individual users must access the APIs with the OpenTopography provided key"; keys may not be embedded so third parties bypass one-user-one-key; **for-profit product integration needs an Enterprise key**; some data is academic-only. Each dataset keeps its own licence. **[VERIFIED: read at https://opentopography.org/usageterms on 2026-12-10]**. Use it for convenience in development only; take licences from the original provider. |
| **ANADEM** (South America bare-earth 30 m, on OpenTopography since June 2026) | ML-derived DTM from GLO-30 with vegetation removed. | OpenTopography, DOI 10.5069/G9736P4G. | ≈ 20–40 GB continent **[ESTIMATE]**. | Release note has no licence **[VERIFIED: read at https://opentopography.org/node/3620 on 2026-12-10]**; a search result reports CC BY 4.0 **[UNVERIFIED]**. Derived from Copernicus DEM, so the Copernicus notice applies as well **[ASSUMPTION]**. |
| **Canada HRDEM** (CanElevation) | DTM and DSM, 1 m or 2 m lidar in the south, 2 m optical DSM in the north. **CGVD2013**; UTM NAD83(CSRS). Projects are not edge-matched. | GeoTIFF directories; STAC API (`hrdem-lidar`). | Pilot 1 m: 10–30 GB **[ESTIMATE]**. | Open Government Licence – Canada 2.0: "Copy, modify, publish, translate, adapt, distribute or otherwise use the Information … including for commercial purposes"; attribution "Contains information licensed under the Open Government Licence – Canada." **[VERIFIED: read at https://open.canada.ca/en/open-government-licence-canada and https://open.canada.ca/data/en/dataset/957782bf-847c-4644-a757-e383c0057995 on 2026-12-10]** |
| **Canada MRDEM-30** (replaces CDEM for new work) | DTM and DSM, 30 m, CGVD2013, EPSG:3979. The DSM is "partially based on the GLO-30 version of the Copernicus DEM"; the DTM removes forest and settlement. | VRT/COG for streaming, STAC, WMS. | Pilot under 200 MB. | OGL-Canada **[VERIFIED: read at https://open.canada.ca/data/en/dataset/18752265-bda3-498c-a4ba-9dfe68cb98da on 2026-12-10]**. Carries Copernicus DEM content, so add the Copernicus notice **[ASSUMPTION]**. |
| **Mexico INEGI CEM 3.0** | 15 m nominal, from 1:50 000 contours (2012–2013). Published critiques say the true resolution is coarser and it is unsuitable for hydrology (search result, secondary). | INEGI portal. | — | INEGI free-use terms: commercial exploitation, copying, distribution and adaptation allowed; credit "Fuente: INEGI, [product]"; do not imply an official INEGI position; **"notificar al usuario final de cualquier análisis o transformación"**. **[VERIFIED: read at https://www.inegi.org.mx/inegi/terminos.html on 2026-12-10]**. Product facts **[UNVERIFIED]**. |
| **South America national data** | Argentina **MDE-Ar** v2.1: 30 m national (vertical ref SRVN16) and 5 m photogrammetric areas; free download; **no licence stated** **[VERIFIED: read at https://www.ign.gob.ar/NuestrasActividades/Geodesia/ModeloDigitalElevaciones/Introduccion on 2026-12-10]**. Brazil: no national lidar; some states publish 1 m lidar (search result) **[UNVERIFIED]**. Uruguay, Chile, Colombia: not checked **[UNVERIFIED]**. | | | There is **no 1 m-class open lidar for any South American analogue** in VISION §4. This is a real gap, not a search failure. |

### 1.2 Bathymetry

| Product | Facts | Access and size | Licence |
|---|---|---|---|
| **GEBCO_2026 Grid** (current; DESIGN and the earlier note say "GEBCO" without a year) | Global land and ocean, 15″ (~450 m). "assuming all of them to be referred to mean sea level". Ice-surface and sub-ice versions, plus a Type Identifier (TID) grid saying which cells are measured and which are interpolated. | netCDF, GeoTIFF, ASCII. Global zip 4 GB (7 GB unpacked); subset app at download.gebco.net; OPeNDAP via CEDA. Pilot: a few MB. | "placed in the public domain and may be used free of charge". May copy, publish, distribute, adapt and commercially exploit. Conditions: acknowledge the source; do not imply endorsement by GEBCO, IHO or IOC; do not mislead about the source; not for navigation. **[VERIFIED: read at https://www.gebco.net/data-products/gridded-bathymetry-data and https://www.gebco.net/data-products/gridded-bathymetry/terms-of-use on 2026-12-10]** |
| **SRTM15+ V2.x** (Tozer et al. 2019) | 15″; the base that GEBCO builds on. | Figshare, FTP. | "The page does not state a licence or terms of use." **[VERIFIED: read at https://topex.ucsd.edu/WWW_html/srtm15_plus.html on 2026-12-10]**. No licence means no grant. Use GEBCO instead. |
| **ETOPO 2022** (NOAA) | 15″, 30″, 60″; ice-surface and bedrock; geoid-height layers supplied. | GeoTIFF, netCDF (THREDDS), Grid Extract. 15″ global ≈ 5–8 GB **[ESTIMATE]**. | No licence on the product page; cite DOI 10.25921/fd45-gt74 **[VERIFIED: read at https://www.ncei.noaa.gov/products/etopo-global-relief-model on 2026-12-10]**. NOAA/NCEI: not subject to US copyright **[ASSUMPTION: same as CRM statement]**. |
| **GMRT v4.5.1** | Multibeam synthesis at 25–120 m over a GEBCO 2026 base. | MapTool, web services. | "Creative Commons Attribution 4.0 International (CC BY 4.0)"; not for navigation. **[VERIFIED: read at https://www.gmrt.org/about/terms_of_use.php and https://www.gmrt.org/about/ on 2026-12-10]** |
| EMODnet | Not Americas; skipped as instructed. | | |

### 1.3 Hydrography and inland water

| Product | Facts | Access and size | Licence |
|---|---|---|---|
| **HydroSHEDS v1 core** (3″, 15″, 30″: DEM, conditioned DEM, flow direction, accumulation) | SRTM-based. | GeoTIFF. Measured on the download page: North America 3″ DEM 2.85 GB, flow direction 0.92 GB, accumulation 2.41 GB; South America 2.48 / 0.82 / 2.10 GB; 15″ layers 35–130 MB each. | **WWF "HydroSHEDS Version 1 – License Agreement"**, not CC. "free for non-commercial and commercial use", but: licence to "integrate the Licensed Materials with Derivative Works"; distribution only "incorporated into any Derivative Works to End Users, subject to … an end user license agreement with terms that are at least as protective"; "In no event shall Licensee license or distribute the Licensed Materials as a stand-alone product"; a long mandatory attribution paragraph (Exhibit B); WWF owns "any modifications, extensions, or improvements of the Licensed Materials however developed"; indemnity clause. **[VERIFIED: read at https://data.hydrosheds.org/file/technical-documentation/HydroSHEDS_TechDoc_v1_4.pdf on 2026-12-10]** |
| **HydroRIVERS v1.0, HydroBASINS v1c, GloRiC v1.0** | River lines with order and discharge; nested basins (levels 1–12, with an endorheic flag); river-reach classification. | Shapefile / geodatabase. HydroRIVERS global 544 MB; GloRiC 575 MB. | "freely available for scientific, educational and commercial use", "same license agreement as the HydroSHEDS core products" (the WWF licence above). **[VERIFIED: read at https://www.hydrosheds.org/products/hydrorivers, https://www.hydrosheds.org/products/hydrobasins and https://www.hydrosheds.org/products/gloric on 2026-12-10]** |
| **HydroSHEDS v2** | 1″ (~30 m) core layers; "currently limited to the Americas". | hydrosheds.org/downloads-core-data-v2. Size not on the page. | "The data are distributed under a CC-BY 4.0 license." **[VERIFIED: read at https://www.hydrosheds.org/products/hydrosheds-v2 on 2026-12-10]**. **The licence did become more permissive, but only for v2 and for the products below — not for v1 HydroRIVERS/HydroBASINS.** |
| **HydroLAKES v1.0**, **HydroATLAS v1.0**, **GLWD v2** | 1.4 M lake polygons with depth and volume; basin/river/lake attributes; 33 wetland classes at 15″. | HydroLAKES 820 MB; BasinATLAS 4 GB, RiverATLAS 2.6 GB, LakeATLAS 1.5 GB; GLWD on Figshare 8.2 GB. | "Creative Commons Attribution (CC-BY) 4.0 International License" on each page. **[VERIFIED: read at https://www.hydrosheds.org/products/hydrolakes, https://www.hydrosheds.org/hydroatlas and https://www.hydrosheds.org/products/glwd on 2026-12-10]** |
| **MERIT-Basins v0.7/v1.0** | Vector flowlines and unit catchments from MERIT Hydro. | Google Drive, Globus. | Site states CC BY-NC-SA 4.0 for reachhydro content; a Zenodo derivative is tagged cc-by-nc-sa-4.0. **[VERIFIED: read at https://www.reachhydro.org/home/params/merit-basins and Zenodo API record 24665799 on 2026-12-10]** |
| **USGS NHDPlus HR** (legacy; NHD "retired" 1 Oct 2023) and **3DHP** (replacement) | US flowlines, catchments, value-added attributes; 3DHP is elevation-derived hydrography. | `prd-tnm.s3.amazonaws.com/StagedProducts/Hydrography/NHDPlusHR/` by HU4; geodatabase plus rasters. 3DHP: services at 3dhp.nationalmap.gov and a yearly ScienceBase download. HU4 ≈ 0.5–3 GB **[ESTIMATE]**. | USGS public domain (National Map statement above). **[VERIFIED: read at https://www.usgs.gov/national-hydrography/access-national-hydrography-products and https://www.usgs.gov/3d-hydrography-program/access-3dhp-data-products on 2026-12-10]** |
| **GRWL V01.01** (Allen & Pavelsky 2018) | River widths at 30 m from Landsat. | Zenodo 1297434: summary 43 MB, masks 394 MB, vectors 3.1 GB. | CC BY 4.0 **[VERIFIED: read at https://zenodo.org/records/1297434 on 2026-12-10]** |
| **SWORD v17c** (2026-11-01; v17b is the SWOT Version D release) | Reaches and nodes with width, slope, elevation. | Zenodo; GeoPackage 2.0 GB, netCDF 1.8 GB. | CC BY 4.0 **[VERIFIED: read at https://zenodo.org/records/15299138 and Zenodo API record 23870877 on 2026-12-10]** |
| **JRC Global Surface Water v1.5** (1984–2024) | Occurrence, seasonality, recurrence, transitions, monthly history; 30 m; 10° GeoTIFF tiles. | Direct download and script; also in Earth Engine. Pilot: under 500 MB. | "produced under the Copernicus Programme and is provided free of charge, without restriction of use"; cite Pekel et al. 2016; maps credit "Source: EC JRC/Google". **[VERIFIED: read at https://global-surface-water.appspot.com/download on 2026-12-10]** |
| **USGS water data** (Great Salt Lake stage and salinity) | Stage, discharge, water quality. | New Water Data APIs at api.waterdata.usgs.gov (OGC API, STAC); free API key for higher rate limits; `dataRetrieval` for R/Python. Tiny. | "for the most part, is in the public domain"; may contain marked copyrighted material. **[VERIFIED: read at https://api.waterdata.usgs.gov/docs/ on 2026-12-10]** |
| **Hydroweb.next** (CNES/Theia) and **DAHITI** (TUM) | Altimetric lake and river levels. | Hydroweb: STAC API, login. DAHITI: API v2, "free of charge … after a short registration process". | Terms pages not readable today **[UNVERIFIED]**. DAHITI's landing page says nothing on commercial use or redistribution **[VERIFIED: read at https://dahiti.dgfi.tum.de/en/ on 2026-12-10]**. Not needed for a pilot. |
| **Endorheic basins** | Use the endorheic flag in HydroBASINS/BasinATLAS and lake type in HydroLAKES; no separate dataset is needed. | | As for those products. |

### 1.4 Geology and tectonics

| Product | Facts | Licence |
|---|---|---|
| **EarthByte plate models / GPlates 2.5 sample data** (Zahirovic 2022, Müller 2019/2022, Merdith 2021, Cao 2020 and others) | Rotation files, plate polygons, coastlines; MB-scale. | "Data by the EarthByte Group is licensed under a Creative Commons Attribution 3.0 Unported License." **[VERIFIED: read at https://www.earthbyte.org/gplates-2-5-software-and-data-sets/ on 2026-12-10]**. The bundle also includes third-party layers (GSHHG, ETOPO1, EMAG2) with their own terms. Per-model licences differ; read each model's own LICENSE file. GPlates the program is GPL v2 only **[VERIFIED: GitHub `GPlates/GPlates` COPYING on 2026-12-10]** — use it as a tool, never link it. |
| **Seafloor age grids** (Seton et al. 2020) | Age, spreading rate; 2′ and 6′ grids. | "licensed under the Creative Commons Attribution 4.0 International License" **[VERIFIED: read at https://www.earthbyte.org/webdav/ftp/earthbyte/agegrid/2020/LICENSE.txt on 2026-12-10]** |
| **PB2002** (Bird 2003) | Plate boundaries, 52 plates. | Author's page returned a connection reset and then 404 **[UNVERIFIED]**. No licence known; treat as "no grant". EarthByte and the USGS provide alternatives. |
| **GLiM v1.0** (Hartmann & Moosdorf 2012) | Lithology, 16 classes. PANGAEA holds only the **0.5° gridded** version (37.8 kB). The full vector map is offered through CCGM and a Dropbox link with no licence stated. | 0.5° grid: "Creative Commons Attribution 3.0 Unported" **[VERIFIED: read at https://doi.pangaea.de/10.1594/PANGAEA.788537 on 2026-12-10]**. Full-resolution vector: no licence on the group page **[VERIFIED: read at https://www.geo.uni-hamburg.de/en/geologie/forschung/aquatische-geochemie/glim.html on 2026-12-10]** — ask the authors before use. |
| **Macrostrat** (API v2.6.0) | Columns, units, geologic map polygons (aggregated from many surveys). | "All data are licensed under Creative Commons BY 4.0 International"; citation "Peters, S.E. et al. Macrostrat: a platform for geological data integration and deep-time research." **[VERIFIED: read at https://macrostrat.org/api/v2/meta on 2026-12-10]**. Source maps come from many agencies; Macrostrat's CC BY label on them is its own claim **[ASSUMPTION]**. |
| **USGS SGMC** | US state geologic map compilation. | USGS pages returned 403/404 **[UNVERIFIED]**; USGS-authored data is US public domain per the USGS copyright page **[VERIFIED: read at https://www.usgs.gov/information-policies-and-instructions/copyrights-and-credits on 2026-12-10]**. |
| **OneGeology** | Portal of national maps; every layer has its own licence. | Not assessed **[UNVERIFIED]**. Not recommended; too heterogeneous. |
| **CRUST1.0**, **LITHO1.0** | 1° crust and lithosphere models. | "The page does not state a licence or terms of use" (both). **[VERIFIED: read at https://igppweb.ucsd.edu/~gabi/crust1.html and https://igppweb.ucsd.edu/~gabi/litho1.0.html on 2026-12-10]** |
| **Smithsonian GVP, Volcanoes of the World 5.x** | Holocene and Pleistocene volcano catalogue. | Terms page is behind a browser check **[UNVERIFIED]**. Search results report that the Smithsonian Terms of Use allow "personal, educational and other non-commercial purposes" and need written permission otherwise. Treat as RED on the commercial question. |
| **Hotspot catalogues** | Lists in papers (e.g. Courtillot 2003, Morgan & Morgan 2007). | No dataset licence; a list of coordinates is factual **[ASSUMPTION]**. Not checked on provider pages **[UNVERIFIED]**. |
| **Slab2** (USGS, Hayes 2018) | Subduction-slab depth, dip, strike grids. | "CC0 1.0 Universal" **[VERIFIED: read at https://www.usgs.gov/data/slab2-a-comprehensive-subduction-zone-geometry-model on 2026-12-10]** |
| **GEM Global Active Faults** | Fault traces with slip type and rate. | "Attribution-ShareAlike 4.0 International" **[VERIFIED: read at https://raw.githubusercontent.com/GEMScienceTools/gem-global-active-faults/master/LICENSE.txt on 2026-12-10]** |
| **Geomorpho90m** (Amatulli 2019) | Slope, curvature, roughness, geomorphon landforms; 3″ and 7.5″. | "Creative Commons Attribution 4.0 International" **[VERIFIED: read at https://doi.pangaea.de/10.1594/PANGAEA.899135 on 2026-12-10]**. It is computed from **MERIT DEM** (NC or ODbL), so the CC BY label may not be the whole story **[ASSUMPTION]**. Cheap to recompute from a clean DEM. |
| **Iwahashi landform classes**, **GlobSed** | | Not reached (GlobSed redirected twice to a catalogue page) **[UNVERIFIED]**. |

### 1.5 Climate

| Product | Facts | Licence |
|---|---|---|
| **ERA5** and **ERA5-Land** monthly means | ERA5: 0.25° atmosphere, 0.5° waves. ERA5-Land: 0.1° (native about 9 km). GRIB/netCDF. CDS API with free registration. Pilot: MBs. | Catalogue shows "CC-BY licence"; the licence page is titled "CC-BY licence (rev. 1)". Attribution: "Contains modified Copernicus Climate Change Service information [year]" (or "Generated using …") and "Neither the European Commission nor ECMWF is responsible for any use that may be made of the Copernicus information or data it contains." **[VERIFIED: read at https://cds.climate.copernicus.eu/datasets/reanalysis-era5-single-levels-monthly-means?tab=overview, https://cds.climate.copernicus.eu/licences/cc-by and https://confluence.ecmwf.int/display/CKB/How+to+acknowledge+and+cite+a+Climate+Data+Store+%28CDS%29+catalogue+entry+and+the+data+published+as+part+of+it on 2026-12-10]**. I could not confirm the date it changed, or that "rev. 1" is plain CC BY 4.0 with no additions **[UNVERIFIED]**. |
| **CHELSA V2.1** | 30″ (~1 km) temperature, precipitation, bioclim, PET, snow; downscaled ERA5. | "Creative Commons Zero 1.0 (CC0 1.0)" **[VERIFIED: read at https://www.envidat.ch/dataset/chelsa-climatologies on 2026-12-10]**. The chelsa-climate.org front page states no licence. |
| **WorldClim 2.1** | 30″ normals. | **Trap, confirmed.** "The data are freely available for academic use and other non-commercial use. Redistribution or commercial use is not allowed without prior permission." **[VERIFIED: read at https://www.worldclim.org/about.html on 2026-12-10]** |
| **TerraClimate** | ~4 km monthly water balance, PDSI. v1.0 used WorldClim normals; **v1.1 uses CHELSA 2.1**. | No licence on the site **[VERIFIED: read at https://www.climatologylab.org/terraclimate.html on 2026-12-10]**. Often described elsewhere as CC0 **[UNVERIFIED]**. Use v1.1 only. |
| **PRISM** (US) | 800 m and 4 km normals. | "may be freely reproduced and distributed"; credit "PRISM Group, Oregon State University, https://prism.oregonstate.edu, accessed [date]"; the group "retains rights to ownership"; commercial use is not addressed. **[VERIFIED: read at https://prism.oregonstate.edu/terms/ on 2026-12-10]** |
| **CHIRPS v2 / v3** | 0.05° precipitation, 50°S–50°N. v2 production ends after December 2026. | "CHIRPS data is in the public domain as registered with Creative Commons." **[VERIFIED: read at https://www.chc.ucsb.edu/data/chirps on 2026-12-10]** |
| **Köppen-Geiger** (Beck et al. 2023; a "V3" file is now offered) | 1 km classes. | **Inconsistent on the provider page:** the text says CC BY 4.0 and commercial use allowed, but the link goes to **CC BY-NC 4.0**. **[VERIFIED: read at https://www.gloh2o.org/koppen/ on 2026-12-10]**. Figshare's licence field was empty via API. Read the licence file inside the archive before use. |
| **CGIAR Global Aridity Index and PET v3.1** | 30″. | Figshare blocked the page and the API licence field was empty **[UNVERIFIED]**. It is computed from WorldClim; assume WorldClim's restrictions reach it **[ASSUMPTION]**. Compute aridity from CHELSA instead. |

### 1.6 Cryosphere, ecology and coast

| Product | Facts | Licence |
|---|---|---|
| **RGI 7.0** (NSIDC-0770) and **GLIMS** (NSIDC-0272) | Glacier outlines; shapefile/CSV. | NSIDC pages name no licence: "As a condition of using these data, you must cite the use of this data set." **[VERIFIED: read at https://nsidc.org/data/nsidc-0770/versions/7 and https://nsidc.org/data/nsidc-0272/versions/1 on 2026-12-10]**. RGI 7.0 is usually cited as CC BY 4.0, but rgidata.org did not resolve today **[UNVERIFIED]**. |
| **Global Mangrove Watch v4.1** (v4.1.12, 2026; annual 1985–2025; v3 covers 1996–2020) | Mangrove extent; raster and vector. v4.1: 12 GB; v3: 5.3 GB, one epoch ≈ 70 MB. | CC BY 4.0 for both **[VERIFIED: read at https://zenodo.org/records/21346456 and https://zenodo.org/records/6894273 on 2026-12-10]** |
| **Global tidal flats** (Murray et al. 2019/2022) | 30 m, 1984–2016 in three-year steps. | "Creative Commons Attribution 4.0 International License"; "Any use of the intertidal data must include proper acknowledgement, including citing the associated journal article." **[VERIFIED: read at https://developers.google.com/earth-engine/datasets/catalog/UQ_murray_Intertidal_v1_1_global_intertidal on 2026-12-10]**. The provider's own site timed out; download outside Earth Engine if possible. |
| **Global tidal marshes 2020 v2.6** (Worthington et al. 2024) | 10 m; 154 tiles; 202 MB. | CC BY 4.0 **[VERIFIED: read at https://zenodo.org/records/8420753 on 2026-12-10]** |
| **Allen Coral Atlas** | Reef geomorphic and benthic maps from Planet imagery. | Terms page 404; attribution page has no licence; site footer "©2026 Arizona State University All Rights Reserved." **[VERIFIED: read at https://allencoralatlas.org/ on 2026-12-10]**. Map licence (reported CC BY 4.0) **[UNVERIFIED]**. |
| **GSHHG 2.3.7** (2017) | Shorelines from WVS, WDBII and Atlas of the Cryosphere. | "GNU Lesser General Public License" **[VERIFIED: read at https://www.soest.hawaii.edu/pwessel/gshhg/ on 2026-12-10]**. LGPL on data is awkward. Prefer Natural Earth (public domain per the earlier note) or a coast traced from the DEM. |
| **OSM coastlines / land polygons** | Best free coastline detail. | "copyright OpenStreetMap contributors and available under the ODbL"; "If you alter or build upon our data, you may distribute the result only under the same license." **[VERIFIED: read at https://osmdata.openstreetmap.de/data/coastlines.html and https://www.openstreetmap.org/copyright on 2026-12-10]** |
| **FES2014 / FES2022 tides** (AVISO) | Tidal constituents, 1/16° and 1/30°, netCDF. | Access through authenticated FTP/SFTP after registration. FES2014 "delivered for all purposes (scientific, commercial,...)". **AVISO License Agreement, Issue 20, effective 10 August 2026**: "inspired by … CC-BY 4.0. It is not CC-BY 4.0 itself"; use, share and adapt "for any purpose, including commercial purposes"; attribution with citation and a link to the licence; **no sharing of the original unmodified data "through any operational platform intended for onward mass distribution"**; this "does not restrict Sharing Adapted Material"; **FES2022 tidal currents are non-commercial only**. **[VERIFIED: read at https://www.aviso.altimetry.fr/en/data/products/auxiliary-products/global-tide-fes.html and https://www.aviso.altimetry.fr/fileadmin/documents/data/License_Aviso.pdf on 2026-12-10]** |
| **TPXO** | Tide model. | "available for academic research and other non-commercial uses and require registration"; commercial licence by contacting the authors; "No other companies besides ModEM-geophysics may distribute TPXO/OTPS." **[VERIFIED: read at https://www.tpxo.net/tpxo-products-and-registration on 2026-12-10]** |
| **Wave climate**: ERA5 waves (0.5°); **WAVEWATCH III hindcasts** (NOAA) | Significant wave height, period, direction. | ERA5 as above. WW3: only a directory listing was reachable **[UNVERIFIED]**; NOAA product. ERA5 waves are enough. |
| **ESA WorldCover** v100 (2020), v200 (2021) | 10 m, 11 classes. `s3://esa-worldcover` (anonymous), STAC. | "CC-BY 4.0" **[VERIFIED: read at https://registry.opendata.aws/esa-worldcover-vito/ on 2026-12-10]** |
| **Landsat**, **Sentinel-2** | Imagery. | Landsat: "There are no restrictions on Landsat data downloaded from the USGS; it can be used or redistributed as desired." **[VERIFIED: read at https://www.usgs.gov/faqs/are-there-any-restrictions-use-or-redistribution-landsat-data on 2026-12-10]**. Sentinel: reproduction, distribution, communication to the public, adaptation; notice "Contains modified Copernicus Sentinel data [Year]". **[VERIFIED: read at https://sentinels.copernicus.eu/documents/247904/690755/Sentinel_Data_Legal_Notice on 2026-12-10]**. Not needed for the pilot. |
| **Global deltas** (Nienhuis et al. 2020) | About 11 000 deltas with morphology and fluxes. | OSF page (10.17605/OSF.IO/S28QB) rendered empty **[UNVERIFIED]**. |
| **Barrier-island inventories** | Published in papers (e.g. Stutz & Pilkey 2011; Mulhern et al. 2017). | Not found as a licensed dataset **[UNVERIFIED]**. Derive from CUDEM and tidal-flat maps instead. |

### 1.7 Synthetic sources: simulators

Licences as detected by the GitHub licence API on 2026-12-10 **[VERIFIED: `https://api.github.com/repos/<repo>/license` on 2026-12-10]**:

| Simulator | Licence | Note |
|---|---|---|
| fastscapelib (C++/Python) | GPL-3.0 | The Python framework `fastscape` is BSD-3-Clause; the older Fortran library is GPL-3.0. |
| Landlab | MIT | Safest reference solver. |
| goSPL | GPL-3.0 | |
| Badlands | **LGPL-3.0** | The brief assumed GPL; GitHub reports LGPL-3.0. |
| pyDeltaRCM | MIT | |
| LaMEM | **MIT** (as detected) | Historically GPL v3; confirm from the repository before relying on it. |
| ASPECT | GPL v2 or later (LICENSE file text) | Depends on deal.II (LGPL). |
| PhysicsNeMo | Apache-2.0 | |

**[ASSUMPTION — confirm with a lawyer; not advice.]** The output of a program is generally not a derivative work of the program, and the GPL FAQ says the same of GPL programs, unless the output copies a substantial part of the program's own text. On that basis, trajectories produced by running a GPL or LGPL simulator unmodified, as a separate process, can train a closed model. The conditions that keep this clean: (a) do not copy simulator source into Tethys; (b) do not link GPL code into the shipped engine; (c) keep any modified simulator private or publish it under its licence; (d) example input files and bundled datasets shipped with a simulator have their own copyright — do not train on those, generate your own scenarios; (e) record the simulator version and licence in the data manifest. Porting an algorithm by reading GPL source closely is a separate risk; work from the papers.

### 1.8 Pretrained models and ML-ready corpora

| Item | What it is | Licence finding |
|---|---|---|
| **Terrain Diffusion / InfiniteDiffusion weights** (DESIGN ref. 11) | Hugging Face `xandergos/terrain-diffusion-30m`, `-90m` and others. | Code MIT; weights tagged `license:mit`. The 30 m model card says "trained on the 30m Copernicus GLO-30 dataset"; the repository README has the coarse model use **ETOPO** and **WorldClim `bio 30s`**. **[VERIFIED: GitHub README and Hugging Face API/model card on 2026-12-10]**. WorldClim forbids commercial use and redistribution, and the Copernicus notice is absent. An MIT tag on weights cannot grant more than the author had. **RED for shipping; fine to read as research.** |
| **Major TOM Core-DEM** | 1.84 M Copernicus GLO-30 patches, 356², reprojected to UTM. | Tagged **CC BY-SA 4.0**, with the Copernicus notice. **[VERIFIED: Hugging Face API and dataset card on 2026-12-10]**. The share-alike is added by the curators. Going to the Copernicus source avoids it. |
| Other Hugging Face hits | `whereyaheading/copernicus-glo30-h3-terrain`, `Emulated-Inc/copernicus-dem-glo30-tiles` ("other"); `novaia/world-heightmaps-*` and ASTER re-tilings (Apache-2.0 labels on data whose source terms differ); `SmonkingSheep/Erosion_heightmaps` (CC BY-NC-SA). | Labels are uploader claims. None is a safe shortcut. **[VERIFIED: Hugging Face API on 2026-12-10]** |
| **AWS Terrain Tiles** (Mapzen) | Global bare-earth-ish mosaic in web-mercator tiles; `s3://elevation-tiles-prod`. | A mix: 3DEP, SRTM, GMTED, ETOPO1 (public domain), ArcticDEM, CDEM (OGL-Canada), INEGI, EU-DEM and several national CC BY sets; each needs its attribution line. **[VERIFIED: read at https://registry.opendata.aws/terrain-tiles/ and https://github.com/tilezen/joerd/blob/master/docs/attribution.md on 2026-12-10]**. Provenance per pixel is unclear and the resampling is lossy; not for training. |
| **Google Earth Engine** | Catalogue plus compute. | "Services can be used only for Non-Commercial Activities or Government Research Activities"; non-commercial excludes "charging or receiving a fee for Applications or data created by use of the Services"; commercial use goes through a paid programme; catalogue data keeps its third-party licence. No clause on ML training. **[VERIFIED: read at https://earthengine.google.com/terms/ on 2026-12-10]**. Do not put it in the pipeline. |
| **Microsoft Planetary Computer**, **Source Cooperative** | STAC catalogues over the same public data. | Their terms pages rendered empty or 404 today **[UNVERIFIED]**. Each dataset keeps its own licence **[ASSUMPTION]**. Usable as mirrors; prefer provider buckets. |
| Zenodo | No ready-made, cleanly licensed Americas terrain training corpus was found. | — |

**Conclusion on shortcuts: there is none worth taking.** The clean sources are already cloud-optimised and anonymous; a small `pystac-client` + `rasterio` script reaches them directly.

---

## 2. Traffic-light table

GREEN = safe for closed-source, commercial-capable use including shipping derived weights, attribution only. AMBER = usable with listed conditions, or legally unsettled for weights. RED = non-commercial, no-derivatives, share-alike that would bind weights or worlds, or registration-restricted.

**[ASSUMPTION]** for the whole table: whether trained weights or generated terrain are a "derivative", "adaptation" or "derived database" of the training data is unsettled law in most places. GREEN means the licence allows it *even if they are*.

| Light | Dataset | Why / conditions |
|---|---|---|
| GREEN | USGS 3DEP, NHDPlus HR, 3DHP, NWIS, Landsat | US public domain; credit requested. |
| GREEN | USGS Slab2 | CC0. |
| GREEN | NASA NASADEM, SRTM, GEDI | CC0 by NASA policy; citation urged. |
| GREEN | NOAA coastal lidar, CUDEM, CRM, ETOPO 2022 | Open; attribution requested; no implied endorsement; do not present modified data as original. |
| GREEN | GEBCO_2026 | Public domain with conditions: acknowledge, no implied endorsement. |
| GREEN | CHELSA V2.1 | CC0. |
| GREEN | CHIRPS | Public domain. |
| GREEN | Canada HRDEM | OGL-Canada 2.0 attribution line. |
| GREEN | ArcticDEM/REMA; HydroSHEDS v2; HydroLAKES; HydroATLAS; GLWD v2; GRWL; SWORD; GMW v3/v4.1; tidal marshes; tidal flats; Macrostrat; GMRT; ERA5/ERA5-Land; WorldCover; seafloor age grids (CC BY 4.0); EarthByte data and GLiM 0.5° grid (CC BY 3.0) | Attribution, state changes, link the licence. **Needs the `THIRD_PARTY.md` allow-list to accept CC BY** before anything derived is embedded. |
| GREEN | INEGI CEM | Free-use terms; also tell end users that the data was transformed. |
| GREEN | JRC Global Surface Water | "without restriction of use"; cite. |
| GREEN | Sentinel data | Legal notice wording. |
| AMBER | **Copernicus DEM GLO-30/GLO-90** | Own licence. Conditions if any adapted form is distributed: exact "produced using Copernicus WorldDEM-30 …" notice; the liability sentence inside the mod's licence or notice; bind downstream users to the same; no implied endorsement; terminable on breach. Whether weights count as "adapted" data is unsettled. Does not say "commercial" in either direction. |
| AMBER | MRDEM-30, ANADEM | Contain Copernicus DEM; ANADEM licence unverified. |
| AMBER | HydroSHEDS v1 core, HydroRIVERS, HydroBASINS, GloRiC | WWF licence: commercial allowed, but no stand-alone redistribution, end-user licence must be at least as protective, fixed attribution paragraph, indemnity. Fine for internal statistics. |
| AMBER | AW3D30 | Commercial use free but "notify JAXA in advance"; product terms unverified (site down). |
| AMBER | FES2014 / FES2022 (heights) | Registration; AVISO licence; no mass redistribution of originals; FES2022 currents non-commercial. |
| AMBER | MERIT DEM / MERIT Hydro **under ODbL** | Registration; derived *databases* must be released under ODbL. Whether weights or generated terrain are a "Derivative Database" or a "Produced Work" is unsettled. |
| AMBER | Geomorpho90m | CC BY 4.0 label, MERIT upstream. Recompute from a clean DEM. |
| AMBER | Köppen-Geiger (Beck) | Page contradicts itself (CC BY vs CC BY-NC link). |
| AMBER | PRISM | Free to reproduce and distribute with credit; ownership retained; commercial not addressed. |
| AMBER | TerraClimate v1.1, SRTM15+, CRUST1.0, LITHO1.0, PB2002, GLiM full vector, MDE-Ar, hotspot lists | **No licence stated.** Absence of a licence is not permission. Use only for facts and statistics after asking the authors. |
| AMBER | RGI 7.0 / GLIMS | Citation is the only stated condition; CC BY 4.0 unverified. |
| AMBER | GSHHG | LGPL on data. |
| AMBER | OpenTopography API | Personal key; not for product integration; some data academic-only. Development convenience only. |
| AMBER | Allen Coral Atlas, Nienhuis deltas, Hydroweb, DAHITI, SGMC, GlobSed, Iwahashi, WW3 hindcasts, Planetary Computer, Source Cooperative | Terms not readable today. |
| RED | **FABDEM** | Reported CC BY-NC-SA 4.0; commercial licence from Fathom. (Unverified today — still RED.) |
| RED | MERIT DEM / Hydro **under CC BY-NC**; **MERIT-Basins** (CC BY-NC-SA) | Non-commercial; share-alike for MERIT-Basins. |
| RED | **TanDEM-X 90 m** | Scientific use only; no transfer to third parties; no publication. |
| RED | **WorldClim 2.1**; CGIAR aridity (built on it); TerraClimate v1.0 | Non-commercial; no redistribution. |
| RED | **TPXO** | Non-commercial, registration, no redistribution. |
| RED | Smithsonian GVP | Non-commercial without written permission (unverified today). |
| RED | GEM Global Active Faults (CC BY-SA 4.0); OSM coastlines (ODbL) | Share-alike would attach to adapted data. Usable only for internal look-ups that never ship. |
| RED | Google Earth Engine (platform) | Free tier is non-commercial only. |
| RED | Terrain Diffusion weights; Major TOM Core-DEM | WorldClim in the training data; curator-added share-alike. |
| RED | Copernicus DEM EEA-10, GLO-30-R | Restricted licences in the same PDF. |

### Which datasets hinge on the "commercial" question

Tethys is a free All-Rights-Reserved mod today. For most RED items, "free" does **not** rescue them:

- **Hinge mainly on commercial vs non-commercial:** MERIT DEM and MERIT Hydro (NC option), TPXO, Smithsonian GVP, FES2022 currents, Google Earth Engine, AW3D30 (only a notification duty), the OpenTopography key rules.
- **Blocked regardless of commercial status:** FABDEM and MERIT-Basins (share-alike would force the weights or tables open under NC-SA, which contradicts ARR), WorldClim (no redistribution), TanDEM-X 90 m (scientific use, no third-party transfer), GEM faults and OSM (share-alike).
- **[ASSUMPTION]** CC's "NonCommercial" means "not primarily intended for or directed towards commercial advantage or monetary compensation". A free mod probably qualifies; download-count payouts, ads, donations, paid early access or a later paid edition might not. Whether any of that fits Minecraft's EULA and the mod platforms' monetisation rules is **the owner's call**. **[PROPOSAL]** Decide once, now, that the corpus must be commercial-capable. It costs almost nothing in data quality (the only real loss is a bare-earth global 30 m DEM) and avoids retraining later.

---

## 3. Attribution ledger template

**[PROPOSAL]** Keep one row per dataset in `THIRD_PARTY.md` (if anything derived ships) and repeat it in each model card. The existing file already records source, version, licence and sha256; add the fields in bold.

```markdown
## <Dataset name> <version>
- **Role:** validation statistics | conditioning input | supervised training target | not shipped (dev only)
- **What ships:** nothing | summary statistics (file, table name) | model weights (file, hash) | lookup table
- Provider / upstream URL:
- Product ID, version, release date:
- **Access date and method:** (bucket, API, DOI)
- **Area used:** (bounding boxes or tile IDs)
- Licence name and URL; **date the licence was read**; **archived copy of the licence text** (path, sha256)
- **Required notice (verbatim):**
- **Changes made:** (reprojected to …, resampled to … m, datum shifted from … to …, masked, patched)
- sha256 of each raw file (manifest path):
- **Upstream datasets this one is derived from** (and their notices):
- **Open questions / conditions accepted** (registration, notification sent, EULA flow-down):
```

Verbatim notices collected today (use exactly as written):

| Dataset | Notice |
|---|---|
| USGS (3DEP, hydrography) | "Map services and data available from U.S. Geological Survey, National Geospatial Program." |
| NOAA | Credit NOAA / NCEI as source; add "Modified from NOAA data; not original NOAA data"-style wording **[PROPOSAL wording; the requirement is not to imply it is unaltered]**; no endorsement. |
| NASA | No mandatory text (CC0); cite the product DOI. |
| GEBCO | Acknowledge "GEBCO Compilation Group (2026) GEBCO 2026 Grid" with its DOI **[ASSUMPTION: the exact citation is in the documentation shipped with the grid; copy it from there]**; no implied endorsement by GEBCO, IHO or IOC. |
| Copernicus DEM (modified) | "produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved" **and** "The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-30". (Replace 30 with 90 for GLO-90.) |
| ERA5 / C3S | "Contains modified Copernicus Climate Change Service information [year]." and "Neither the European Commission nor ECMWF is responsible for any use that may be made of the Copernicus information or data it contains." Plus the catalogue DOI. |
| Sentinel | "Contains modified Copernicus Sentinel data [Year]". |
| Canada | "Contains information licensed under the Open Government Licence – Canada." |
| INEGI | "Fuente: INEGI, [nombre del producto]" plus a statement that the data was transformed. |
| ArcticDEM | "DEMs provided by the Polar Geospatial Center under NSF-OPP awards 1043681, 1559691, 1542736, 1810976, and 2129685." Cite Porter et al. 2023, DOI 10.7910/DVN/3VDC4W. |
| HydroSHEDS v1 family | The full Exhibit B paragraph beginning "This product [name] incorporates data from the HydroSHEDS version 1 database which is © World Wildlife Fund, Inc. (2006-2022) and has been used herein under license. …" |
| CC BY 4.0 sets | Title, authors, DOI, "licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/)", and "modified: [what]". |
| Macrostrat | "Peters, S.E. et al. Macrostrat: a platform for geological data integration and deep-time research. https://macrostrat.org, accessed on (date)". |
| JRC GSW | "Source: EC JRC/Google"; cite Pekel et al. 2016. |
| AVISO FES | "The FES2022 Tide product was funded by CNES, produced by LEGOS, NOVELTIS and CLS and made freely available by AVISO." plus a link to the AVISO licence. |
| PRISM | "PRISM Group, Oregon State University, https://prism.oregonstate.edu, accessed [date]." |
| Simulators | Name, version, commit, licence, and "used as an external tool to generate training data; no source code incorporated". |

---

## 4. Recommended minimum pilot corpus **[PROPOSAL]**

### 4.1 Principle

Use only GREEN sources plus Copernicus DEM (AMBER, accepted with its notice), and treat everything real as **validation statistics first**. No real-DEM supervised training in the pilot.

### 4.2 Products

| Need | Product | Why this one |
|---|---|---|
| Regional relief, all 10 areas | Copernicus GLO-30 (AWS COG) | Only consistent 30 m source across both continents. DSM — see pitfalls. |
| Bare-earth relief, US areas | 3DEP 1/3″, clipped to the box | Public domain; bare earth. |
| Block-scale relief, US areas | 3DEP 1 m, **one 10 × 10 km window per area** | The only source at 1 block ≈ 1 m. |
| Fjord area in Canada/Alaska | HRDEM or MRDEM-30 DTM (Canada); IfSAR 5 m (Alaska) | Bare earth where lidar is missing. |
| Coast and shelf | CUDEM 1/9″ or 1/3″ (US coastal areas); GEBCO_2026 subset with TID grid (all coastal areas) | Topobathy across the shoreline; honest shelf at 450 m. |
| Drainage | HydroSHEDS v2 (1″, CC BY) for both continents; NHDPlus HR for the HU4s touching US boxes | Avoids the WWF v1 licence. |
| Lakes, widths | HydroLAKES; GRWL summary; SWORD | Lake size-frequency; channel-width scaling. |
| Water history | JRC GSW occurrence and seasonality tiles | Playas, terminal-lake extent change. |
| Lake stage and salinity | USGS water-data API for Great Salt Lake gauges | Terminal-basin budget check. |
| Climate | CHELSA V2.1 climatologies (windowed reads); ERA5 monthly winds and waves | CC0 at 1 km; ERA5 only for circulation and wave climate. |
| Rock type | Macrostrat API per box; SGMC for US boxes | Erodibility classes. |
| Tectonic setting | Slab2; EarthByte plate polygons; seafloor age | Small, clean. |
| Coast ecology | GMW (one epoch), tidal marsh 2020, tidal flats | Habitat validation. |
| Glaciers | RGI 7.0 regions 01, 02, 17 | Citation-only condition. |
| Land cover mask | WorldCover v200 | To mask forest and buildings out of DSM statistics. |

Deliberately **not** in the pilot: FABDEM, MERIT, WorldClim, TPXO, TanDEM-X, GVP, GEM faults, OSM, HydroRIVERS/HydroBASINS v1, any pretrained terrain model, Earth Engine.

### 4.3 Ten analogue areas (≈ 100 × 100 km each)

Boxes are west, south, east, north in degrees (WGS84). They are starting points; shift them after a first look.

| # | VISION §4 analogue | Area | Bounding box (W, S, E, N) | Fine-scale source |
|---|---|---|---|---|
| 1 | Alaska, BC, coastal PNW | Olympic Peninsula west coast (sea stacks, rainforest, glaciated core) | −124.80, 47.40, −123.45, 48.40 | 3DEP 1 m, CUDEM |
| 1b | (same row, fjords) | Glacier Bay / Lynn Canal, SE Alaska | −136.90, 58.00, −135.00, 59.00 | IfSAR 5 m; ArcticDEM 10 m (check Alaska coverage) |
| 2 | Cascades, Rockies, Sierra | Mount Rainier and the Cascade crest to the dry side | −122.40, 46.40, −121.00, 47.30 | 3DEP 1 m |
| 3 | Yellowstone, Snake River Plain | Yellowstone caldera and canyon | −111.20, 44.10, −109.90, 45.00 | 3DEP 1 m (partial) |
| 4 | Colorado Plateau, Basin and Range | Eastern Grand Canyon and Kaibab | −113.00, 35.70, −111.80, 36.60 | 3DEP 1 m |
| 5 | Great Salt Lake, Bonneville | Bonneville Salt Flats to the west half of Great Salt Lake | −113.90, 40.50, −112.60, 41.40 | 3DEP 1 m; NWIS gauges; GSW |
| 6 | Altiplano, Salar de Uyuni | Salar de Uyuni and its southern margin | −68.20, −20.70, −67.00, −19.80 | GLO-30 only; GSW seasonality |
| 7 | Great Plains, Mississippi, Gulf | Mississippi birdfoot delta and Barataria barrier islands | −90.30, 28.90, −89.00, 29.80 | 3DEP 1 m, CUDEM, NOAA topobathy lidar |
| 8 | Florida, Caribbean | Ten Thousand Islands, Everglades, Florida Bay | −81.60, 24.90, −80.40, 25.90 | 3DEP 1 m, CUDEM, GMW |
| 9 | Amazon, Guiana Highlands | Roraima and Kukenán tepuis, Gran Sabana | −61.30, 4.80, −60.20, 5.70 | GLO-30 only (canopy bias) |
| 10 | Andes, Atacama, Patagonia | Torres del Paine and the Southern Patagonian Icefield margin | −74.00, −51.40, −72.60, −50.50 | GLO-30 only; RGI |
| C | "Everyday terrain" control | Flint Hills, Kansas (rolling plains) | −97.00, 38.00, −95.80, 38.90 | 3DEP 1 m |

Area 1b and the control make twelve boxes; drop them if the budget is tight. Areas 6, 9 and 10 have **no bare-earth and no sub-30 m source** — say so in every report that uses them.

### 4.4 Expected download size **[ESTIMATE]**

| Item | Size |
|---|---|
| GLO-30, 12 boxes (2–4 tiles each at 17–40 MB) | 1–1.5 GB |
| 3DEP 1/3″, 8 US boxes, clipped by windowed read | 3–6 GB (whole tiles: up to 14 GB) |
| 3DEP 1 m, one 10 × 10 km window in 8 boxes | 1–2 GB |
| IfSAR / HRDEM for 1b | 1–3 GB |
| CUDEM for boxes 1, 7, 8 | 3–8 GB |
| GEBCO_2026 subsets + TID | under 0.1 GB (or 4 GB for the global file) |
| HydroSHEDS v2 layers for the boxes | 1–3 GB (size not published) |
| NHDPlus HR, about 8 HU4s | 5–15 GB |
| HydroLAKES, GRWL summary, SWORD (netCDF) | 2.7 GB |
| GSW tiles, CHELSA windows, ERA5 subsets, WorldCover tiles | 2–4 GB |
| GMW one epoch, tidal marsh, tidal flats, RGI, Slab2, plates, Macrostrat | under 1.5 GB |
| **Total** | **about 20–45 GB; set a hard cap of 50 GB** |

Whole-Americas equivalents are in §1 (GLO-30 ≈ 130–150 GB; 3DEP 1/3″ ≈ 350–450 GB; 1 m lidar DEMs tens of TB). **None of that is needed until a pilot shows a use for it.**

### 4.5 Harmonisation pitfalls

1. **Vertical datums differ by metres.** 3DEP: NAVD88 in CONUS, other datums in Alaska, Hawaii and territories. CUDEM and coastal lidar: NAVD88 or local orthometric. New CRM volumes and Copernicus DEM: EGM2008. NASADEM, MERIT: EGM96. ArcticDEM and TanDEM-X: **ellipsoidal** (tens of metres from the geoid). HRDEM: CGVD2013. MDE-Ar: SRVN16. GEBCO: "assumed mean sea level". NAVD88 minus EGM2008 is roughly −0.5 to +1.5 m across CONUS **[ASSUMPTION: order of magnitude; compute with PROJ grids]**. This is irrelevant for slope statistics and decisive for anything at the shoreline (marsh, mangrove, delta-plain elevation, tidal range of 0.3–3 m). **[PROPOSAL]** Convert every raster to one vertical frame per area with PROJ/`gdalwarp` and the official geoid grids, record the transformation string in the manifest, and never mix frames inside one statistic.
2. **None of these datums is local mean sea level or mean high water.** Marsh and mangrove elevation only make sense relative to tidal datums. NOAA VDatum does this for US coasts **[UNVERIFIED: not checked today]**; elsewhere use FES2014 amplitudes (AMBER) or report elevations relative to the local GSW shoreline.
3. **Topobathy seam at the shoreline.** GEBCO land comes from different sources than its ocean and is 450 m; pasting GLO-30 over it leaves a step and a fictitious 0 m shelf edge. Copernicus DEM has no ocean tiles and flat water. Use CUDEM where it exists; elsewhere keep land and sea statistics separate and do not compute nearshore slope across the seam.
4. **DSM against DTM.** Copernicus DEM, AW3D30, ArcticDEM, TanDEM-X and (mostly) SRTM measure the top of canopy and buildings. In areas 1, 9 and 10 that is 10–40 m of forest, which flattens valleys, raises roughness and creates false "cliffs" at clearings. Mask with WorldCover tree and built-up classes before computing slope and curvature, or restrict to bare ground. 3DEP, HRDEM DTM and MRDEM DTM are bare earth.
5. **Water flattening and hydro-enforcement in 3DEP.** Lakes are flat planes, wide rivers are stepped or gently sloped planes with banks cut in, and bridges may be removed or left as dams. Channel-bed shape under water is **not** in the data. Channel width can be measured; depth and bed slope cannot. Mask flattened water (zero-slope connected regions; NHD water polygons) before slope and curvature statistics.
6. **GLO-30 water and voids.** Water bodies are flattened and edited; steep terrain has infilled voids (from other DEMs) flagged in the auxiliary masks (EDM, FLM, WBM), which the AWS COG copy also carries per tile **[ASSUMPTION: check the tile folder]**. Exclude filled cells from statistics. High-latitude tiles have wider longitude spacing (1.5× at 50–60°, 2× at 60–70°): areas 1b and 10 are not square-pixel at 1″.
7. **Project seams in 1 m data.** 3DEP 1 m and HRDEM tiles come from separate surveys with different years, point densities and no edge-matching. Keep each 10 × 10 km window inside one project.
8. **Geographic grids are not metric.** Reproject each box to its UTM zone (or a local equal-area CRS) with bilinear or cubic resampling before any slope, area or spectral statistic. Flow routing after resampling can break; route on the native grid or re-condition.
9. **Interpolated bathymetry.** Most GEBCO ocean cells are predicted from satellite gravity. Use the TID grid to restrict "seafloor roughness" statistics to measured cells.
10. **Time.** GLO-30 is 2011–2015 radar; lidar is 2010–2025 by project; GSW is 1984–2024. Great Salt Lake and Uyuni shorelines differ between sources by kilometres. Record acquisition dates.
11. **INEGI CEM** is contour-derived and reported unfit for hydrology; do not use it for drainage statistics.

### 4.6 Tooling **[PROPOSAL]**

- **Read:** GDAL 3.8+ with `/vsicurl/` and `/vsis3/` (`AWS_NO_SIGN_REQUEST=YES`) and `rasterio` windowed reads, so only the bytes inside each box are transferred. `pystac-client` for the PGC, NOAA, NRCan and WorldCover STAC catalogues. `cdsapi` for ERA5. `dataRetrieval` or plain HTTPS for USGS water data.
- **Transform:** `gdalwarp` with explicit `-s_srs`/`-t_srs` including vertical CRS (for example `EPSG:4269+5703` → `EPSG:326xx+3855`), PROJ network grids enabled, and the full pipeline string written to the manifest.
- **Store:** raw files untouched in a git-ignored cache; harmonised layers as COG per area; training shards as Zarr v3 (GeoZarr conventions for CRS and transform) only once training starts. The Rust side can read Zarr with `zarrs` and GeoTIFF with `tiff`, both already listed in the earlier crate note.
- **Track:** a plain `manifest.jsonl` per area — URL, ETag, byte size, sha256, access date, licence ID, licence-text hash, notice, transformation — is enough for a 50 GB pilot. DVC becomes worthwhile only when shards are versioned and shared between the two machines. Commit the manifest and the statistics JSON; never the rasters (this matches the existing rule in `THIRD_PARTY.md`).
- **Archive the licence text** next to the manifest on the day of download. The AVISO licence changed in August 2026 and the Copernicus PDF in 2025; a URL is not a record.

---

## 5. Critique of DESIGN §6.3.1

### 5.1 Errors and weak points

1. **No licence column, and one wrong implicit assumption.** The table lists providers as if they were equivalent. They are not: Copernicus DEM has its own licence with flow-down duties; HydroSHEDS v1 has a WWF agreement; EarthByte is CC BY 3.0; goSPL is GPL-3.0 and Badlands LGPL-3.0. The closing sentence ("do not assume redistribution rights") is right but the table gives no way to act on it.
2. **HydroSHEDS is out of date.** v2 (1″, Americas, CC BY 4.0) is released and is the better choice on both resolution and licence. The earlier dataset note says "v2 is CC-BY 4.0" and "v1 … free … with attribution"; the v1 part understates the WWF conditions.
3. **"Bare-earth elevation … Alaska valleys" from 3DEP.** Alaska is mostly 5 m IfSAR, with only limited 1/3″ lidar-derived coverage. ArcticDEM is a DSM, has ellipsoidal heights, and withholds Alaska strips after June 2022.
4. **GEBCO is 15″ (≈ 450 m) and mostly interpolated.** It can calibrate shelf width and break depth. It cannot inform "PNW cliffs", estuaries, barrier islands or any coastal morphodynamics; that needs CUDEM-class topobathy, which exists only for the US.
5. **ERA5 is too coarse for what the design wants from it.** 0.25° (≈ 28 km) cannot resolve a rain shadow across one range. ERA5 is also a model, not an observation. Use CHELSA (1 km, CC0) or PRISM (US) for orographic precipitation, and ERA5 only for winds and waves.
6. **Resolution against "block scale" is never stated.** The design needs one sentence per model family: *one grid cell = N blocks = M real metres*. With horizontal compression, a 30 m DEM cell may correspond to one block, in which case GLO-30 is adequate for regional shape. But VISION's targets (streams 2–5 blocks wide, sea stacks, cliffs, passes 30 blocks wide) are features presented at about 1:1, i.e. 1–10 m real. Only 3DEP and HRDEM lidar reach that, so **there is no block-scale analogue data for the Altiplano, Amazon/Guiana, Andes or Patagonia rows**. The "local conditional refinement" family would be trained on US and Canadian morphology only.
7. **Patch size against feature size.** 256² at 30 m is 7.7 km: smaller than one valley system, so Hack's law, drainage density and basin statistics cannot be computed per patch. Those need whole basins from the hydrography products.
8. **"Hold out entire geographic provinces."** With nine corpus groups each chosen to be a unique landform class, holding one out tests extrapolation to an unseen class, not generalisation. Use spatial block splits inside each province, keep whole provinces as a separate out-of-distribution test, and use other continents as the design already suggests.
9. **Snapshots, not trajectories — stated, then not followed through.** The text says it correctly, but the table still offers observational datasets under a heading that feeds "coastal morphodynamics" and "glacier" operators. The only real time series available are decadal: JRC GSW (1984–2024), GMW (1985–2025), tidal flats (1984–2016), repeat coastal lidar, ArcticDEM strips, gauge records. They validate short-term behaviour (shoreline change, lake level), never million-year operators.
10. **DSM bias is mentioned but not planned for.** "Account for differing surface/bare-earth products" needs a method (land-cover masking, or a DTM product). The convenient DTMs are RED (FABDEM, MERIT) or unverified (ANADEM).
11. **Links point at viewers and login portals.** The Digital Coast link is an interactive viewer; the Copernicus link is the registration portal. The anonymous buckets are what a pipeline needs (§1).
12. **Conflict with the repository's own rule.** `THIRD_PARTY.md` allows only permissive code licences, CC0 and public domain. The design's whole corpus is CC BY or stricter. §11 of the design ("Licensing conflicts") does not mention this.
13. **Pretrained shortcut in the references.** Reference 11 (InfiniteDiffusion) is cited as a learned-refinement lead. Its released weights involve WorldClim; they must not be fine-tuned or shipped.
14. **Arithmetic check:** 256² × 16 × 4 bytes = 4 MiB and 1 000 samples ≈ 3.9 GiB are correct.

### 5.2 Omissions

Lithology and structure (GLiM, Macrostrat, SGMC) as conditioning for erodibility; river width (GRWL, SWORD); lakes (HydroLAKES) and surface-water history (GSW) for terminal basins; tides and waves for the coast (FES, ERA5 waves); salt marsh and tidal flats alongside mangroves; glacier outlines by RGI rather than GLIMS; slab geometry, faults, volcano positions and crustal thickness for the tectonic families; a vertical-datum plan with named frames; a decision on which artefacts ship and under what notice; a registration ledger (who accepted which terms, when).

### 5.3 What data each use actually needs

| Use | What is needed | Licence exposure |
|---|---|---|
| **Validation statistics** (most of the vision) | Per-area numbers: hypsometric curve and integral, slope and curvature distributions, relief at several window sizes, drainage density, Hack's law exponent, Strahler ratios, channel concavity, width–area and width–discharge scaling, lake size-frequency, shelf width, coastline fractal dimension, class areas of marsh/mangrove/tidal flat against tidal range and wave height. | Lowest. **[ASSUMPTION]** Aggregate statistics are facts, not copyrightable expression, and a few hundred numbers are not a "substantial part" of a database. But contract terms (registration agreements, non-commercial clauses) can still bind the *act of using* the data, so stay with GREEN and AMBER sources even for statistics. |
| **Conditioning inputs** (fields a model or the simulator reads) | Coarse boundary conditions and priors: climate normals, rock classes, plate setting. Tethys generates its own; real fields are only needed to set realistic ranges. | Low; again mostly statistics. |
| **Supervised operator training** (erosion, coast, glacier surrogates) | **Synthetic trajectories** from Tethys's own solver and from Landlab / fastscapelib / pyDeltaRCM. Real data cannot supply these. | Depends only on the simulator-output assumption in §1.7. |
| **Supervised refinement** (conditional diffusion or super-resolution) | Real high-resolution DEM patches paired with their coarsened versions: 3DEP 1 m and 1/3″, HRDEM. | The only place where the weights-as-derivative question really bites. With public-domain 3DEP it does not arise. With Copernicus DEM it does. **[PROPOSAL]** Train refinement on 3DEP/HRDEM only; use GLO-30 for statistics only. |

**Net effect:** the M5 erosion surrogate needs no real data at all. The "Americas corpus" is a validation and calibration library of a few tens of gigabytes. A shipped model that touched only public-domain and CC0 data would need no third-party notice beyond a courtesy credit.

---

## 6. Things that changed or surprised (for the earlier dataset note)

- GEBCO is now **GEBCO_2026**; GMRT 4.5.1 uses it as its base.
- HydroSHEDS **v2 is live for the Americas** under CC BY 4.0; v1 products keep the WWF licence.
- NHD was **retired** in 2023; 3DHP replaces it; NHDPlus HR is frozen.
- Global Mangrove Watch is at **v4.1** with annual maps 1985–2025.
- SWORD is at **v17c**.
- The **AVISO licence was rewritten in August 2026** and now explicitly allows commercial use with a mass-redistribution limit.
- CHIRPS v2 stops after December 2026; v3 exists.
- JAXA's ALOS site was **down** on the day of this review.
- Badlands is **LGPL-3.0**, and LaMEM shows as **MIT**, on GitHub.
- The Köppen-Geiger page links to CC BY-**NC** while saying CC BY.

---

## 7. Coverage of this review

Read and verified today: 3DEP, NOAA coastal lidar, CRM, Copernicus DEM (full licence), NASA policy, MERIT DEM/Hydro, TanDEM-X 90, ArcticDEM, OpenTopography terms, OGL-Canada, HRDEM, MRDEM, INEGI terms, MDE-Ar, GEBCO, GMRT, ETOPO, HydroSHEDS v1 (full licence) and v2, HydroRIVERS, HydroBASINS, HydroLAKES, HydroATLAS, GLWD, GloRiC, MERIT-Basins, NHDPlus HR/3DHP, GRWL, SWORD, GSW, USGS water API, EarthByte, age grid, GLiM grid, Macrostrat, Slab2, GEM faults, Geomorpho90m, CRUST1.0, LITHO1.0, ERA5, CHELSA, WorldClim, TerraClimate, PRISM, CHIRPS, Köppen, NSIDC RGI/GLIMS, GMW, tidal marsh, tidal flats, GSHHG, OSM, AVISO/FES (full licence), TPXO, WorldCover, Landsat, Sentinel notice, Earth Engine terms, simulator licences, Terrain Diffusion, Major TOM.

Not verified (page unreachable; each is marked in §1): FABDEM, AW3D30 product terms, CUDEM metadata, 3DEP datum FAQ, NASADEM and GEDI product pages, ANADEM licence, PB2002, GLiM vector terms, SGMC, OneGeology, GVP, hotspot lists, Iwahashi, GlobSed, the date ERA5 moved to CC BY, RGI 7.0's CC BY label, CGIAR aridity, Allen Coral Atlas, Nienhuis deltas, barrier-island inventories, WW3 hindcasts, Hydroweb and DAHITI terms, Planetary Computer and Source Cooperative terms, Uruguay/Chile/Colombia/Brazil national data, the list of GLO-30 restricted tiles.

---

## 8. Open questions for the owner or a lawyer

**For the owner**

1. **Allow-list.** Will `THIRD_PARTY.md` accept CC BY 4.0/3.0, OGL-Canada, the GEBCO terms and the Copernicus DEM licence for *data-derived* artefacts? If not, shipped artefacts are limited to public-domain and CC0 sources (3DEP, NOAA, NASA, CHELSA, CHIRPS, Slab2).
2. **Commercial-capable or not.** Is the corpus required to stay usable if Tethys is ever monetised in any way? (Recommended: yes.) Minecraft EULA and mod-platform monetisation are yours to weigh.
3. **What ships.** Statistics tables only, model weights, or nothing derived from real data? This decides how much of §2 matters.
4. **Copernicus DEM.** Accept its notice and liability sentence inside the mod's licence text if anything derived from it ships? Or keep it development-only?
5. **Registrations.** Are you willing to register personally with AVISO, Copernicus Data Space, CDS, Earthdata and OpenTopography? Each is a contract in your name. MERIT, TPXO and TanDEM-X registrations are not recommended.
6. **Scale mapping.** How many real metres is one block in each model family? Without this the resolution question in §5.1 item 6 cannot be closed.
7. **South America at fine scale.** Accept that block-scale refinement is learned from North American lidar only, or drop learned refinement for those analogues?
8. **Budget.** Is a 50 GB cache on the training machine acceptable, and where does it live?
9. Should the earlier note `docs/research/2026-11-17-resources-crates-and-datasets.md` be corrected (HydroSHEDS v1 terms, GEBCO year, GLiM licence now known for the 0.5° grid, Köppen ambiguity)? I did not edit it.

**For a lawyer**

10. Are trained weights a "derivative work", "adaptation" (CC), "Adapted/Value-Added Product" (Copernicus, AVISO) or "Derivative Database" (ODbL) of the training rasters, in the owner's jurisdiction and in the EU (database right)? Does the EU text-and-data-mining exception help a private individual distributing a mod?
11. Does generated terrain from such weights carry any obligation back to the training data?
12. Are aggregate statistics computed from a restricted dataset free of its licence, where access required accepting terms (registration contracts, non-commercial clauses)?
13. Is simulator output free of the simulator's GPL/LGPL, including when the scenario files are adapted from the simulator's own examples?
14. Does a free ARR mod with platform payouts or donations count as "non-commercial" under CC BY-NC and under provider-specific wording?
15. Copernicus DEM Article 6(c) and 6(e): do they apply to a mod that ships only weights or statistics, and does the "all rights reserved" notice sit acceptably beside the repository's own ARR licence?
16. HydroSHEDS v1: do statistics or a learned model count as "Licensed Materials incorporated into Derivative Works", triggering the end-user-licence and Exhibit B duties?
17. For datasets with **no** licence statement (SRTM15+, CRUST1.0, LITHO1.0, TerraClimate, MDE-Ar, PB2002): is use of the factual content safe without permission, or should written permission be requested?
18. Does CC BY 4.0's "no additional restrictions" clause conflict with distributing adapted material inside an All-Rights-Reserved package?
